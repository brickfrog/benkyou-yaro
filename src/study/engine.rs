use super::{
    coding::Runner, planner, Action, Course, Edits, Format, HistoryEntry, Item, Log, Notebook,
    Options, Outcome, Phase, Rating, Request, ResultKind, Session, Summary, Turn, RECENT,
};
use crate::graph::Kind;
use crate::progress::{self, Review, Source};
use crate::sched::Fluencies;
use crate::store;
use serde_json::{json, Value};
use std::path::Path;

const MAX_TEXT: usize = 64 * 1024;

pub(super) fn diagnostic(course: &Course, item: &Item) -> bool {
    !matches!(item.format, Format::Code { .. } | Format::Lesson { .. })
        && course
            .graph
            .node(&item.node)
            .is_some_and(|node| node.gradable && matches!(node.kind, Kind::Skill | Kind::Tool))
        && (matches!(item.format, Format::SelfCheck { .. })
            || course.items.iter().any(|other| {
                other.node == item.node
                    && (matches!(other.format, Format::Code { .. })
                        || matches!(other.format, Format::Fluency { .. })
                            && !matches!(item.format, Format::Fluency { .. }))
            }))
}

pub(super) fn log(path: &Path) -> Result<Log, String> {
    let file = super::log_path(path);
    match std::fs::read(&file) {
        Ok(data) => serde_json::from_slice(&data).map_err(|e| format!("{}: {e}", file.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Log::default()),
        Err(e) => Err(format!("{}: {e}", file.display())),
    }
}

pub(super) fn check_active(path: &Path, course: &Course) -> Result<(), String> {
    if let Some(turn) = log(path)?.active.and_then(|s| s.turn) {
        current(course, &turn).map_err(|_| {
            "finish the active prompt before replacing a fallback activity".to_string()
        })?;
    }
    Ok(())
}

/// Check an explicit topic before launching a long-lived browser process.
pub fn check_focus(path: &Path, id: &str) -> Result<(), String> {
    let course = Course::read(path)?;
    if let Some(active) = log(path)?.active.filter(|s| s.ended.is_none()) {
        if active.options.topic.as_deref() != Some(id) {
            return Err("resume the unfinished session before switching topics".into());
        }
        return Ok(());
    }
    let f = store::load_fluencies(&store::fluency_path(path))?;
    planner::check_topic(&course, &f, id)
}

/// This projection does not start a session or initialize a code runner.
pub fn overview(path: &Path) -> Result<Value, String> {
    let course = Course::read(path)?;
    let f = store::load_fluencies(&store::fluency_path(path))?;
    let log = log(path)?;
    let today = store::today();
    let active = log.active.as_ref().filter(|s| s.ended.is_none());
    let recent = log
        .history
        .iter()
        .rev()
        .take(RECENT)
        .map(|h| &h.summary)
        .collect::<Vec<_>>();
    Ok(json!({
        "target":course.graph.goal.target, "description":course.description, "archived":course.archived,
        "inventory":planner::inventory(&course, &f, &log.notebook, today),
        "placement":super::placement::useful(&course.graph),
        "deadline":course.graph.goal.deadline,"deadline_day":course.graph.goal.deadline.as_deref().and_then(crate::record::day_number),
        "in_progress":active.is_some(), "completed":active.map(|s| s.results.len()),
        "options":active.map(|s| &s.options), "last":recent.first(),
        "recent":recent, "sessions":log.history.len(), "today":today,
        "has_notebook":!log.notebook.notes.is_empty() || !log.notebook.starred.is_empty(),
        "has_code":course.items.iter().any(|i| matches!(i.format, Format::Code {..})),
    }))
}

pub fn topics(path: &Path) -> Result<Value, String> {
    let course = Course::read(path)?;
    let f = store::load_fluencies(&store::fluency_path(path))?;
    let log = log(path)?;
    let day = store::today();
    Ok(json!({
        "goal":course.graph.goal.id, "target":course.graph.goal.target, "today":day,
        "topics":planner::topics(&course, &f, &log.notebook, day),
        "inventory":planner::inventory(&course, &f, &log.notebook, day),
        "sessions":log.history.len(), "recent":log.history.iter().rev().take(RECENT).collect::<Vec<_>>(),
        "in_progress":log.active.is_some_and(|s| s.ended.is_none()),
    }))
}

pub fn act(path: &Path, request: Request, runner: &Runner) -> Result<Value, String> {
    transact(path, request, runner, store::today())
}

impl Log {
    // A previous session could have stopped between the journal and
    // fluency writes. Apply that event before any newer practice result.
    fn recover(
        &mut self,
        path: &Path,
        graph: &crate::graph::Graph,
        f: &mut Fluencies,
    ) -> Result<(), String> {
        if let Some((node, review)) = self.pending.take() {
            if progress::apply(graph, f, &node, review)?.counted {
                store::save_fluencies(&store::fluency_path(path), f)?;
            }
            store::save_json(&super::log_path(path), self)?;
        }
        Ok(())
    }
}

/// Caller holds the goal lock. Used by standalone grades and manual scores.
pub(crate) fn recover_pending(
    path: &Path,
    graph: &crate::graph::Graph,
    f: &mut Fluencies,
) -> Result<(), String> {
    log(path)?.recover(path, graph, f)
}

fn transact(path: &Path, req: Request, runner: &Runner, day: i64) -> Result<Value, String> {
    req.options.validate()?;
    let _lock = store::lock(path)?;
    let course = Course::read(path)?;
    let mut log = log(path)?;
    let fpath = store::fluency_path(path);
    let mut f = store::load_fluencies(&fpath)?;
    let log_file = super::log_path(path);
    log.recover(path, &course.graph, &mut f)?;
    if let Some(revision) = req.revision.as_ref() {
        if !log
            .active
            .as_ref()
            .is_some_and(|s| s.revision() == *revision)
        {
            return Err(
                "this session changed in another tab or terminal. Reload to continue".into(),
            );
        }
    }

    if let Some(ms) = req.edits.response_ms {
        if !matches!(req.action, Action::Answer { .. }) || !(1..=86_400_000).contains(&ms) {
            return Err("response time requires a drill answer and 1–86400000 milliseconds".into());
        }
    }
    let advances = matches!(req.action, Action::Continue | Action::Skip);
    let start = match req.action {
        Action::New => {
            if log.active.as_ref().is_some_and(|s| s.ended.is_none()) {
                return Err("there is an unfinished session. Resume it or finish it before starting another".into());
            }
            true
        }
        Action::Open => log
            .active
            .as_ref()
            .is_none_or(|s| s.ended.is_some_and(|d| d < day)),
        _ => false,
    };
    let mut changed = false;
    if start {
        if let Some(id) = &req.options.topic {
            planner::check_topic(&course, &f, id)?;
        }
        let mut session = Session::new(req.options, day)?;
        session.advance(&course, &f, &log.notebook, day);
        log.active = Some(session);
        changed = true;
    } else if let Some(id) = &req.options.topic {
        if !log
            .active
            .as_ref()
            .is_some_and(|s| s.options.topic.as_ref() == Some(id))
        {
            return Err(
                "another session is selected. Resume it or use --new after finishing it".into(),
            );
        }
    }
    let s = log
        .active
        .as_mut()
        .ok_or("start a session with `benkyou next <goal>` first")?;
    if !matches!(req.action, Action::Open | Action::New) {
        if s.ended.is_some() {
            return Err("this session has ended. Use --new for another one".into());
        }
        let mut ctx = Context {
            course: &course,
            f: &mut f,
            book: &mut log.notebook,
            runner,
            day,
        };
        // Merely looking at the same question in another tab must not
        // invalidate a draft. Elapsed time merges monotonically.
        if matches!(req.action, Action::Save)
            && req.edits.files.is_empty()
            && req.edits.starred.is_none()
            && req.edits.draft.is_none()
            && req.edits.note.is_none()
        {
            s.elapsed = s.elapsed.max(req.edits.elapsed.unwrap_or(0));
        } else {
            log.pending = ctx.perform(s, req.action, req.edits)?;
            s.version = s
                .version
                .checked_add(1)
                .ok_or("session revision overflow")?;
        }
        changed = true;
    }
    if changed {
        if s.ended.is_some() && !s.results.is_empty() {
            if let Some(older) = log.history.len().checked_sub(RECENT) {
                log.history[older].results.clear();
            }
            log.history.push(HistoryEntry {
                summary: Summary::of(s),
                results: s.results.clone(),
            });
        }
        store::save_json(&log_file, &log)?;
        if log.pending.take().is_some() {
            store::save_fluencies(&fpath, &f)?;
            store::save_json(&log_file, &log)?;
        }
    }
    let mut response = view(&course, &log, &f, runner, day)?;
    if response["prompt"]["kind"] == "fluency" && response["phase"] == "question" {
        // A refresh or resume must not turn an old prompt into a fast answer.
        response["prompt"]["timed_start"] = json!(start || advances);
    }
    Ok(response)
}

impl Session {
    fn new(options: Options, day: i64) -> Result<Self, String> {
        Ok(Self {
            id: store::nonce()?,
            version: 0,
            started: day,
            options,
            elapsed: 0,
            results: vec![],
            turn: None,
            ended: None,
            stop: None,
        })
    }
    fn advance(&mut self, course: &Course, f: &Fluencies, book: &Notebook, day: i64) {
        match planner::select(course, f, book, self, day) {
            Ok(turn) => self.turn = Some(turn),
            Err(reason) => self.finish(day, reason),
        }
    }
    fn finish(&mut self, day: i64, reason: &str) {
        self.turn = None;
        self.ended = Some(day);
        self.stop = Some(reason.into());
    }
}

struct Context<'a> {
    course: &'a Course,
    f: &'a mut Fluencies,
    book: &'a mut Notebook,
    runner: &'a Runner,
    day: i64,
}

fn checked_text(text: String) -> Result<String, String> {
    if text.len() > MAX_TEXT {
        Err("answers and notes can each be up to 64 KiB".into())
    } else {
        Ok(text)
    }
}

fn current<'a>(course: &'a Course, turn: &Turn) -> Result<&'a Item, String> {
    course
        .item(&turn.id)
        .filter(|item| turn.fingerprint == item.fingerprint())
        .ok_or_else(|| {
            "the active prompt changed. Finish this session before studying the new material".into()
        })
}

/// A graph repair or a grade outside this session can change what the
/// learner is ready for. Preserve the draft until they recover or finish.
fn available<'a>(course: &'a Course, f: &Fluencies, turn: &Turn) -> Result<&'a Item, String> {
    let item = current(course, turn)?;
    if turn.phase != Phase::Feedback && !course.graph.edges.is_empty() {
        planner::check_topic(course, f, &item.node)?;
    }
    Ok(item)
}

impl Context<'_> {
    fn outcome(&self, item: &Item, result: ResultKind, turn: &Turn) -> Outcome {
        let credit = turn.credit.as_ref();
        Outcome {
            revisions: turn.revisions,
            item: item.id.clone(),
            node: item.node.clone(),
            title: self
                .course
                .graph
                .node(&item.node)
                .expect("validated topic")
                .title
                .clone(),
            prompt: item.prompt.clone(),
            kind: item.kind().into(),
            seconds: if result == ResultKind::Skipped {
                0
            } else {
                item.cost()
            },
            result,
            score: credit.map(|c| c.score),
            source: credit.map(|c| c.source),
            due_day: credit.and_then(|c| c.due_day),
        }
    }

    fn perform(
        &mut self,
        s: &mut Session,
        action: Action,
        edits: Edits,
    ) -> Result<Option<(String, Review)>, String> {
        if let Some(elapsed) = edits.elapsed {
            s.elapsed = s.elapsed.max(elapsed);
        }
        let turn = s.turn.as_mut().ok_or("there is no active prompt")?;
        let item = match available(self.course, self.f, turn) {
            Ok(item) => item,
            Err(_) if matches!(action, Action::Finish) => {
                s.finish(self.day, "material_changed");
                return Ok(None);
            }
            Err(reason) => return Err(reason),
        };
        let question = turn.phase == Phase::Question;
        let lesson = matches!(item.format, Format::Lesson { .. });
        let code = matches!(item.format, Format::Code { .. });
        if edits.response_ms.is_some() && !matches!(item.format, Format::Fluency { .. }) {
            return Err("response time is only available on a fluency drill".into());
        }
        if let Some(note) = edits.note {
            if note.trim().is_empty() {
                self.book.notes.remove(&item.id);
            } else {
                self.book.notes.insert(item.id.clone(), checked_text(note)?);
            }
        }
        if let Some(star) = edits.starred {
            if star {
                self.book.starred.insert(item.id.clone());
            } else {
                self.book.starred.remove(&item.id);
            }
        }
        if self.book.notes.contains_key(&item.id) || self.book.starred.contains(&item.id) {
            self.book
                .prompts
                .entry(item.id.clone())
                .or_insert_with(|| item.prompt.clone());
        } else {
            self.book.prompts.remove(&item.id);
        }
        if let Some(draft) = edits.draft {
            if !question || code || lesson {
                return Err("this activity has no editable draft".into());
            }
            turn.draft = checked_text(draft)?;
        }
        if !edits.files.is_empty() {
            if !question || !code {
                return Err("code files are only editable before submission".into());
            }
            self.runner.open(item, &s.id)?.save(&edits.files)?;
        }

        let mut pending = None;
        let mark = |score: f32, source: Source| Review {
            item: item.key(),
            submission: format!("{}:{}", s.id, s.results.len()),
            source,
            day: self.day,
            score,
            assisted: turn.hint_used,
            guidance: None,
            interval: None,
            scheduled: None,
            implicit_days: 0,
            memory: None,
            rating: None,
            drill: match item.format {
                Format::Fluency { target_ms, .. } => {
                    Some(progress::Drill::new(target_ms, edits.response_ms))
                }
                _ => None,
            },
        };
        let review = match action {
            Action::Save => None,
            Action::Finish => {
                s.finish(self.day, "finished");
                return Ok(None);
            }
            Action::Hint if question && item.hint.is_some() && !lesson => {
                turn.hint_used = true;
                None
            }
            Action::Answer { answer } if question && !code && !lesson => {
                let answer = checked_text(answer)?;
                if answer.trim().is_empty() {
                    return Err("enter a response before checking it".into());
                }
                turn.draft = answer;
                if matches!(item.format, Format::SelfCheck { .. }) {
                    turn.phase = Phase::Rating;
                    None
                } else {
                    let correct = item.check(&turn.draft)?;
                    if !correct
                        && !turn.spelling_check
                        && !turn.hint_used
                        && item.check_spelling(&turn.draft)
                    {
                        turn.spelling_check = true;
                        None
                    } else {
                        Some(mark(if correct { 1. } else { 0. }, Source::Checked))
                    }
                }
            }
            Action::Reveal if question && !lesson && !code => {
                let source = if matches!(item.format, Format::SelfCheck { .. }) {
                    Source::SelfRated
                } else {
                    Source::Checked
                };
                let mut review = mark(0., source);
                review.assisted = true;
                Some(review)
            }
            Action::Rate { rating } if turn.phase == Phase::Rating => {
                let score = match rating {
                    Rating::Again => 0.,
                    Rating::Hard => 0.5,
                    Rating::Good | Rating::Easy => 1.,
                };
                Some(Review {
                    rating: Some(rating),
                    ..mark(score, Source::SelfRated)
                })
            }
            Action::Run if question && code => {
                turn.output = Some(self.runner.open(item, &s.id)?.run()?);
                None
            }
            Action::Submit if question && code => {
                let (mut review, output) = self.runner.open(item, &s.id)?.grade(self.day)?;
                review.assisted |= turn.hint_used;
                // A new session starts from the blank template. After a
                // hinted solution the learner can reproduce even identical
                // code independently. Solved digests still earn no repeats.
                review.submission = format!("{}:{}", s.id, review.submission);
                turn.output = Some(output);
                Some(review)
            }
            Action::Retry
                if code
                    && turn.phase == Phase::Feedback
                    && turn.credit.as_ref().is_some_and(|c| c.score < 1.) =>
            {
                // Keep the program and its hint status while revising it.
                turn.revisions += 1;
                turn.phase = Phase::Question;
                turn.credit = None;
                None
            }
            Action::Skip if question || turn.phase == Phase::Rating => {
                if turn.revisions == 0 {
                    s.results
                        .push(self.outcome(item, ResultKind::Skipped, turn));
                }
                s.advance(self.course, self.f, self.book, self.day);
                return Ok(None);
            }
            Action::Continue if turn.phase == Phase::Feedback || lesson => {
                if lesson {
                    self.book.read.insert(item.fingerprint());
                    s.results.push(self.outcome(item, ResultKind::Read, turn));
                }
                s.advance(self.course, self.f, self.book, self.day);
                return Ok(None);
            }
            _ => return Err("action unavailable. Check the current session's actions".into()),
        };
        if let Some(mut review) = review {
            let diagnostic = diagnostic(self.course, item);
            if diagnostic {
                review.source = Source::Diagnostic;
            }
            let mut credit =
                progress::apply(&self.course.graph, self.f, &item.node, review.clone())?;
            if review.independent()
                && self
                    .book
                    .anki
                    .as_ref()
                    .is_some_and(|a| a.owns(&self.course.graph.goal.id, item))
            {
                credit.due_day = None;
            }
            let outcome = if diagnostic {
                ResultKind::Diagnostic
            } else if review.score < 1. {
                ResultKind::Missed
            } else if review.assisted {
                ResultKind::Assisted
            } else if review.source == Source::SelfRated {
                ResultKind::SelfRated
            } else {
                ResultKind::Correct
            };
            if credit.counted {
                pending = Some((item.node.clone(), review));
            }
            turn.credit = Some(credit);
            turn.phase = Phase::Feedback;
            // Revising a program is still the same timed activity. Each
            // new submission remains separately recorded in fluency history.
            if turn.revisions > 0 && s.results.last().is_some_and(|r| r.item == item.id) {
                s.results.pop();
            }
            s.results.push(self.outcome(item, outcome, turn));
        }
        Ok(pending)
    }
}

/// Produce a portable, opt-in request for more material. Prioritize a
/// missing performance or unresolved question, then extend the last topic.
fn follow_up(
    course: &Course,
    f: &Fluencies,
    inventory: &planner::Inventory,
    results: &[Outcome],
    revisit: &[&Outcome],
) -> Option<Value> {
    use crate::order::{self, OrderKind};
    let access = progress::access(&course.graph, f, &Default::default());
    let reachable =
        |r: &&Outcome| course.item(&r.item).is_some() && !access.missing.contains_key(&r.node);
    let (node, reason) = if let Some(node) = inventory.needs_practice.iter().next() {
        (
            node,
            "Create a checked performance for a skill that still needs direct evidence.",
        )
    } else if let Some(node) = inventory.needs_variant.iter().next() {
        (
            node,
            "Create a new problem that tests transfer to unfamiliar inputs.",
        )
    } else if let Some(r) = revisit.iter().copied().find(reachable) {
        (
            &r.node,
            "Give the learner a different route into this topic, then check it independently.",
        )
    } else {
        (
            &results.iter().rev().find(reachable)?.node,
            "Extend this topic with a new application. Avoid repeating the existing prompts.",
        )
    };
    let n = course.graph.node(node)?;
    // Tool drills and built-in answer keys already check their own
    // performances. Ask for new prompts in the same format.
    let code = course
        .items
        .iter()
        .any(|item| item.node == *node && matches!(item.format, Format::Code { .. }));
    let kind = if n.gradable
        && order::is_practicable_kind(n.kind)
        && (code || inventory.needs_practice.contains(node))
    {
        OrderKind::Exercise
    } else {
        OrderKind::Study
    };
    let mut brief = order::with_progress(&course.graph, f, kind, node, 3).ok()?;
    order::add_material(&mut brief, course, node);
    if let Some(event) = brief["context"]["last_attempt"].as_object_mut() {
        event.remove("submission");
    }
    brief["goal"]["id"] = json!(course.graph.goal.id);
    brief["request"] = json!(reason);
    Some(brief)
}

/// The active projection is also the terminal API. A completed session
/// contains a debrief with concrete next steps and no raw written answers.
fn view(
    course: &Course,
    log: &Log,
    f: &Fluencies,
    runner: &Runner,
    day: i64,
) -> Result<Value, String> {
    let s = log.active.as_ref().ok_or("missing session")?;
    let inventory = planner::inventory(course, f, &log.notebook, day);
    let mut out = json!({
        "target":course.graph.goal.target, "goal":course.graph.goal.id, "today":day,
        "revision":s.revision(), "options":s.options, "summary":Summary::of(s),
        "inventory":inventory, "elapsed":s.elapsed, "stop":s.stop,
        "focused_topic":s.options.topic.as_deref().and_then(|id| course.graph.node(id)).map(|n| &n.title),
    });
    let Some(turn) = &s.turn else {
        let mut seen = std::collections::BTreeSet::new();
        let mut revisit = vec![];
        for result in s.results.iter().rev() {
            if seen.insert(&result.item)
                && (result.result.retry()
                    || matches!(result.result, ResultKind::Diagnostic | ResultKind::Skipped))
            {
                revisit.push(result);
            }
        }
        revisit.reverse();
        out["phase"] = json!("summary");
        out["actions"] = json!(["new"]);
        out["results"] = json!(s.results);
        out["follow_up"] = json!(follow_up(course, f, &inventory, &s.results, &revisit));
        out["revisit"] = json!(revisit);
        out["notes"] = json!(notes(course, &log.notebook));
        out["suggestion"] = json!(if inventory.due > 0 {
            "Review the prompts that still need an independent answer."
        } else if inventory.new > 0 {
            "There is fresh material available for your next session."
        } else if !inventory.needs_variant.is_empty() {
            "Try a fresh problem on the same skill. A repeat of solved code carries no extra credit."
        } else if !inventory.needs_practice.is_empty() {
            "Add a checked exercise for the skill you just assessed."
        } else if inventory.next_due.is_some() {
            "You’re caught up. Return for the next review or choose extra practice."
        } else {
            "You’re caught up with this set."
        });
        return Ok(out);
    };
    let item = match available(course, f, turn) {
        Ok(item) => item,
        Err(reason) => {
            out["phase"] = json!("changed");
            out["actions"] = json!(["finish"]);
            out["draft"] = json!(turn.draft);
            out["message"] = json!(reason);
            return Ok(out);
        }
    };
    let mut prompt = item.present(&format!(
        "{}:{}",
        s.id,
        s.results
            .len()
            .saturating_sub(usize::from(turn.phase == Phase::Feedback))
    ));
    let node = course.graph.node(&item.node).ok_or("topic disappeared")?;
    prompt["title"] = json!(node.title);
    if !node.checkpoints.is_empty() {
        prompt["checkpoints"] =
            json!({"completed":progress::completed(node,f),"total":node.checkpoints.len()});
    }
    prompt["reason"] = json!(turn.reason);
    if log
        .notebook
        .anki
        .as_ref()
        .is_some_and(|a| a.owns(&course.graph.goal.id, item))
    {
        prompt["anki_review"] = json!(true);
    }
    if let Format::Fluency { target_ms, .. } = item.format {
        prompt["drill"] = json!(progress::last_for(f, &item.node, &item.key())
            .and_then(|r| r.drill)
            .filter(|d| d.target_ms == target_ms));
    }
    if turn.phase == Phase::Question && turn.spelling_check {
        prompt["spelling_check"] = json!(
            "Check your spelling and accents. You can edit once before this answer is graded."
        );
    }
    prompt["diagnostic"] = json!(diagnostic(course, item));
    if turn.hint_used {
        prompt["hint"] = json!(item.hint);
    }
    if turn.phase != Phase::Question {
        if let Format::SelfCheck { rubric, .. } = &item.format {
            prompt["rubric"] = json!(rubric);
        }
        prompt["answer_key"] = json!(item.answer_key());
        // Give the checker’s feedback on a failed submission. Keep
        // solution strategies hidden for an independent revision.
        if !matches!(item.format, Format::Code { .. })
            || turn.credit.as_ref().is_some_and(|c| c.score == 1.)
        {
            prompt["explanation"] = json!(item.explanation);
        }
    }
    let mut actions = vec!["save", "finish"];
    if matches!(item.format, Format::Code { .. }) {
        match runner.open(item, &s.id).and_then(|w| w.present()) {
            Ok(code) => prompt["code"] = code,
            Err(error) => prompt["unavailable"] = json!(error),
        }
    }
    match turn.phase {
        Phase::Question => {
            actions.push("skip");
            if !turn.hint_used
                && item.hint.is_some()
                && !matches!(item.format, Format::Lesson { .. })
            {
                actions.push("hint");
            }
            match item.format {
                Format::Lesson { .. } => actions.push("continue"),
                Format::Code { .. } => {
                    if prompt["code"]["can_run"] == true {
                        actions.push("run");
                    }
                    if prompt["code"].is_object() {
                        actions.push("submit");
                    }
                }
                _ => actions.extend(["answer", "reveal"]),
            }
        }
        Phase::Rating => actions.extend(["rate", "skip"]),
        Phase::Feedback => {
            actions.push("continue");
            if matches!(item.format, Format::Code { .. })
                && turn.credit.as_ref().is_some_and(|c| c.score < 1.)
            {
                actions.push("retry");
            }
            out["result"] = json!(s.results.last());
        }
    }
    out["phase"] = json!(turn.phase);
    out["actions"] = json!(actions);
    out["prompt"] = prompt;
    out["draft"] = json!(turn.draft);
    out["credit"] = json!(turn.credit);
    out["output"] = json!(turn.output);
    out["note"] = json!(log.notebook.notes.get(&turn.id));
    out["starred"] = json!(log.notebook.starred.contains(&turn.id));
    Ok(out)
}

pub fn notebook(path: &Path) -> Result<Value, String> {
    let course = Course::read(path)?;
    Ok(json!(notes(&course, &log(path)?.notebook)))
}

fn notes(course: &Course, book: &Notebook) -> Vec<Value> {
    let ids: std::collections::BTreeSet<_> = book.notes.keys().chain(book.starred.iter()).collect();
    let current: std::collections::BTreeMap<_, _> =
        course.items.iter().map(|i| (&i.id, &i.prompt)).collect();
    ids.into_iter()
        .map(|id| {
            json!({
                "item":id, "prompt":current.get(id).copied().or_else(||book.prompts.get(id)),
                "archived":!current.contains_key(id),
                "note":book.notes.get(id), "starred":book.starred.contains(id)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::study::{log_path, sample, Mode};
    use std::fs;

    fn run(path: &Path, day: i64, action: Action) -> Value {
        transact(path, Request::new(action), &Runner::default(), day).unwrap()
    }
    fn answer(s: &str) -> Action {
        Action::Answer { answer: s.into() }
    }

    #[test]
    fn unfinished_work_crosses_midnight_and_finished_work_starts_fresh_when_due() {
        let tmp = store::Scratch::new(&std::env::temp_dir()).unwrap();
        let path = &tmp.path().join("mix.json");
        store::save_json(
            path,
            &Course::from_pairs("mix", "tea :: 茶\ncoffee :: 咖啡").unwrap(),
        )
        .unwrap();
        let first = run(path, 100, Action::Open);
        let mut req = Request::new(Action::Save);
        req.edits.draft = Some("茶".into());
        let saved = transact(path, req, &Runner::default(), 100).unwrap();
        assert_eq!(run(path, 101, Action::Open)["draft"], "茶");
        let mut stale = Request::new(answer("tea"));
        stale.revision = Some(first["revision"].as_str().unwrap().into());
        assert!(transact(path, stale, &Runner::default(), 101).is_err());
        assert_eq!(run(path, 101, Action::Open)["revision"], saved["revision"]);
        assert_eq!(run(path, 101, answer("茶"))["credit"]["due_day"], 104);
        run(path, 101, Action::Continue);
        run(path, 101, answer("咖啡"));
        let done = run(path, 101, Action::Continue);
        assert_eq!(done["phase"], "summary");
        assert_eq!(run(path, 101, Action::Open), done);
        assert_eq!(run(path, 104, Action::Open)["inventory"]["due"], 2);
        assert_eq!(run(path, 104, answer("茶"))["credit"]["due_day"], 115);
        run(path, 104, Action::Finish);
        let mut req = Request::new(Action::New);
        req.options.mode = Mode::Review;
        let next = transact(path, req, &Runner::default(), 104).unwrap();
        assert_eq!(next["prompt"]["prompt"], "coffee");
    }

    #[test]
    fn a_timer_save_does_not_invalidate_a_draft_in_another_tab() {
        let tmp = store::Scratch::new(&std::env::temp_dir()).unwrap();
        let path = &tmp.path().join("focus.json");
        store::save_json(path, &Course::from_pairs("mix", "tea :: 茶").unwrap()).unwrap();
        let first = run(path, 42, Action::Open);
        let revision = Some(first["revision"].as_str().unwrap().to_string());
        let mut heartbeat = Request::new(Action::Save);
        heartbeat.edits.elapsed = Some(30);
        heartbeat.revision = revision.clone();
        let clock = transact(path, heartbeat, &Runner::default(), 42).unwrap();
        assert_eq!(clock["revision"], first["revision"]);
        let mut edit = Request::new(Action::Save);
        edit.edits.draft = Some("茶".into());
        edit.edits.elapsed = Some(29);
        edit.revision = revision;
        let updated = transact(path, edit, &Runner::default(), 42).unwrap();
        assert_ne!(updated["revision"], first["revision"]);
        assert_eq!(updated["elapsed"], 30);
        assert_eq!(updated["draft"], "茶");
    }

    #[test]
    fn a_missing_or_already_committed_review_recovers_exactly_once() {
        let tmp = store::Scratch::new(&std::env::temp_dir()).unwrap();
        let path = &tmp.path().join("roll-forward.json");
        store::save_json(path, &Course::from_pairs("mix", "tea :: 茶").unwrap()).unwrap();
        run(path, 20, Action::Open);
        run(path, 20, answer("茶"));
        let fpath = store::fluency_path(path);
        let fl = store::load_fluencies(&fpath).unwrap();
        let review = fl["q1"].history[0].clone();
        let mut journal = log(path).unwrap();
        journal.pending = Some(("q1".into(), review));
        fs::remove_file(&fpath).unwrap();
        for _ in 0..2 {
            store::save_json(&log_path(path), &journal).unwrap();
            let feedback = run(path, 20, Action::Open);
            assert_eq!(feedback["phase"], "feedback");
            assert_eq!(store::load_fluencies(&fpath).unwrap(), fl);
            assert!(log(path).unwrap().pending.is_none());
        }
        fs::remove_file(&fpath).unwrap();
        store::save_json(&log_path(path), &journal).unwrap();
        progress::record(path, "q1", Review::manual(0.).unwrap()).unwrap();
        let after = store::load_fluencies(&fpath).unwrap();
        assert_eq!(after["q1"].attempts, 2);
        assert_eq!(after["q1"].history[0].source, Source::Checked);
        assert_eq!(after["q1"].history[1].source, Source::Manual);
        assert!(!progress::proven(&after["q1"], &Default::default()));
        assert!(log(path).unwrap().pending.is_none());
    }

    #[test]
    fn feedback_and_lessons_respect_the_estimate_and_actual_time_limits() {
        let tmp = store::Scratch::new(&std::env::temp_dir()).unwrap();
        let path = &tmp.path().join("plan.json");
        store::save_json(path, &sample("chemistry").unwrap()).unwrap();
        let mut req = Request::new(Action::Open);
        req.options.minutes = 1;
        transact(path, req, &Runner::default(), 3).unwrap();
        let done = run(path, 3, Action::Continue);
        assert_eq!(done["stop"], "time_budget");
        assert_eq!(done["inventory"]["demonstrated"], 0);
        let next = run(path, 4, Action::Open);
        assert_eq!(next["prompt"]["id"], "meaning");
        let mut req = Request::new(Action::Reveal);
        req.edits.elapsed = Some(1560);
        let feedback = transact(path, req, &Runner::default(), 4).unwrap();
        assert_eq!(feedback["phase"], "feedback", "never interrupt a prompt");
        assert_eq!(feedback["credit"]["score"], 0.);
        assert_eq!(run(path, 4, Action::Continue)["stop"], "time_budget");
    }

    #[test]
    fn mixed_study_makes_room_for_new_material_in_a_backlog() {
        let tmp = store::Scratch::new(&std::env::temp_dir()).unwrap();
        let path = &tmp.path().join("vocabulary.json");
        let course =
            Course::from_pairs("Vocabulary", "one :: 1\ntwo :: 2\nthree :: 3\nfour :: 4").unwrap();
        store::save_json(path, &course).unwrap();
        let mut open = Request::new(Action::Open);
        open.options.size = 3;
        transact(path, open, &Runner::default(), 10).unwrap();
        for value in ["1", "2", "3"] {
            run(path, 10, answer(value));
            run(path, 10, Action::Continue);
        }
        let first = run(path, 13, Action::Open);
        assert_eq!(first["inventory"]["due"], 3);
        for value in ["1", "2"] {
            run(path, 13, answer(value));
            run(path, 13, Action::Continue);
        }
        assert_eq!(run(path, 13, Action::Open)["prompt"]["id"], "q4");
        run(path, 13, Action::Finish);
        let mut review = Request::new(Action::New);
        review.options.mode = Mode::Review;
        assert_eq!(
            transact(path, review, &Runner::default(), 13).unwrap()["prompt"]["id"],
            "q3"
        );
    }

    #[test]
    fn numeric_tolerance_unicode_and_choice_keys_distinguish_invalid_from_wrong() {
        let course = sample("chemistry").unwrap();
        let q = course.item("co2").unwrap();
        assert!(q.check("32.95 g").unwrap());
        assert!(q.check("3.30e1g").unwrap());
        assert!(!q.check("33.051").unwrap());
        assert!(!q.check("−33").unwrap());
        for invalid in ["NaN", "1e9999", "33 kg", "", "33gg"] {
            assert!(q.check(invalid).is_err());
        }
        assert!(course
            .item("meaning")
            .unwrap()
            .check("none of these")
            .is_err());
        assert!(!course.item("units").unwrap().check("G/mol").unwrap());
        let course = sample("mandarin").unwrap();
        assert!(course
            .item("classifier")
            .unwrap()
            .check("be\u{304}i")
            .unwrap());
        let sequence = course.item("assemble").unwrap();
        assert!(sequence.check("我想要两杯茶，谢谢。").unwrap());
        assert!(sequence.check(r#"["我","我"]"#).is_err());
    }
}

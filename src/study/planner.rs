//! Replan after every activity. Prefer due retrieval and first encounters,
//! add one spaced retry after a miss, and never pad a session to its limit.
use super::{Course, Format, Item, Mode, Notebook, Phase, ResultKind, Session, Turn};
use crate::progress;
use crate::sched::{self, Fluencies, SchedConfig};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Default, Serialize)]
pub(super) struct Inventory {
    pub topics: usize,
    pub demonstrated: usize,
    pub activities: usize,
    pub due: usize,
    pub new: usize,
    pub waiting: usize,
    pub anki: usize,
    pub blocked: usize,
    pub next_due: Option<i64>,
    pub needs_practice: BTreeSet<String>,
    pub needs_variant: BTreeSet<String>,
    pub starred: usize,
    pub notes: usize,
}

#[derive(Default, Serialize)]
struct Topic {
    activities: usize,
    new: usize,
    due: usize,
    anki: usize,
    starred: usize,
    next_due: Option<i64>,
    requires: Vec<String>,
}

/// Keep the topic detail out of the library and per-keystroke projection.
/// Derive it from exactly the same clock and prerequisites as selection.
pub(super) fn topics(course: &Course, f: &Fluencies, book: &Notebook, day: i64) -> Vec<Value> {
    let catalog = Catalog::new(course, f, book, day);
    let mut rows: BTreeMap<&str, Topic> = BTreeMap::new();
    for item in &course.items {
        let row = rows.entry(&item.node).or_default();
        row.activities += 1;
        row.starred += usize::from(book.starred.contains(&item.id));
        match catalog.timing(item) {
            Timing::Due(_) => row.due += 1,
            Timing::Anki => row.anki += 1,
            Timing::New => row.new += 1,
            Timing::Later(d) => row.next_due = Some(row.next_due.map_or(d, |next| next.min(d))),
            _ => {}
        }
    }
    for (id, parents) in &catalog.access.missing {
        rows.entry(id)
            .or_default()
            .requires
            .extend(parents.iter().cloned());
    }
    course
        .graph
        .nodes
        .iter()
        .map(|node| {
            let mut out = json!(rows.remove(node.id.as_str()).unwrap_or_default());
            out["id"] = json!(node.id);
            out["checkpoints"] = json!(node.checkpoints.len());
            out["completed"] = json!(progress::completed(node, f));
            out["title"] = json!(node.title);
            out["kind"] = json!(node.kind);
            out["demonstrated"] = json!(catalog.access.ready.contains(&node.id));
            out["attempts"] = json!(f.get(&node.id).map_or(0, |r| r.attempts));
            out
        })
        .collect()
}

pub(super) fn check_topic(course: &Course, f: &Fluencies, id: &str) -> Result<(), String> {
    if !course.graph.contains(id) {
        return Err(format!(
            "unknown topic {id:?}. List topic ids with benkyou topics <goal>"
        ));
    }
    let access = progress::access(&course.graph, f, &SchedConfig::default());
    if let Some(ids) = access.missing.get(id) {
        let required: Vec<_> = ids.iter().map(String::as_str).collect();
        return Err(format!(
            "topic {id:?} is locked. Practice {} first",
            required.join(", ")
        ));
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Timing {
    Blocked,
    Read,
    New,
    Due(i64),
    Later(i64),
    Transfer,
    Anki,
}

/// Read-only input for session and order. Each topic appears once in
/// priority order. Tutors can repeat the rotation to fill a requested size.
pub struct ConceptPlan {
    pub course: Course,
    pub fluencies: Fluencies,
    pub rotation: Vec<String>,
}

impl ConceptPlan {
    pub fn load(path: &Path) -> Result<Self, String> {
        let _lock = crate::store::lock(path)?;
        // Use only authored activities. A graph with no items keeps its
        // original concept intervals without consulting the exercise bank.
        let course: Course = serde_json::from_value(super::author::read_json(path)?)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let fluencies = crate::store::load_fluencies(&crate::store::fluency_path(path))?;
        let book = if course.items.is_empty() {
            Notebook::default()
        } else {
            course.validate()?;
            super::engine::log(path)?.notebook
        };
        let rotation = concept_rotation(&course, &fluencies, &book, crate::store::today());
        Ok(Self {
            course,
            fluencies,
            rotation,
        })
    }
}

fn concept_rotation(course: &Course, f: &Fluencies, book: &Notebook, today: i64) -> Vec<String> {
    let catalog = Catalog::new(course, f, book, today);
    let mut queues = BTreeMap::new();
    for item in &course.items {
        // A lesson on its own still uses the graph's performance schedule.
        if matches!(item.format, Format::Lesson { .. }) {
            continue;
        }
        let queue = queues.entry(item.node.as_str()).or_insert(None);
        let reason = match catalog.timing(item) {
            Timing::Due(days) => sched::Reason::DueForCheck(days),
            Timing::Transfer => sched::Reason::DueForCheck(0),
            Timing::New => sched::Reason::NewMaterial,
            Timing::Blocked | Timing::Read | Timing::Later(_) | Timing::Anki => continue,
        };
        *queue = Some(queue.map_or(reason, |old| reason.min(old)));
    }
    sched::ranked(
        &course.graph,
        f,
        today,
        &SchedConfig::default(),
        &catalog.access,
        &queues,
    )
}

struct Catalog<'a> {
    goal: &'a str,
    access: progress::Access,
    f: &'a Fluencies,
    book: &'a Notebook,
    today: i64,
}

impl<'a> Catalog<'a> {
    fn new(course: &'a Course, f: &'a Fluencies, book: &'a Notebook, today: i64) -> Self {
        Self {
            goal: &course.graph.goal.id,
            access: progress::access(&course.graph, f, &SchedConfig::default()),
            f,
            book,
            today,
        }
    }

    fn timing(&self, item: &Item) -> Timing {
        if self.access.missing.contains_key(item.node.as_str()) {
            return Timing::Blocked;
        }
        // Only assessed knowledge can be ready before any direct attempt.
        // Leave these prompts available in Extra without inventing a grade,
        // "read" event or review date. Direct practice reopens the topic.
        if !matches!(item.format, Format::Fluency { .. })
            && self.access.ready.contains(&item.node)
            && self.f.get(&item.node).is_none_or(|r| r.attempts == 0)
        {
            return Timing::Read;
        }
        if matches!(item.format, Format::Lesson { .. }) {
            return if self.book.read.contains(&item.fingerprint()) {
                Timing::Read
            } else {
                Timing::New
            };
        }
        let key = item.key();
        let Some(review) = progress::last_for(self.f, &item.node, &key) else {
            if item.id.starts_with("@probe:") && self.access.ready.contains(&item.node) {
                return self.f.get(&item.node).map_or(Timing::Read, |record| {
                    let days = sched::due_in(record, self.today, &SchedConfig::default());
                    if days <= 0 {
                        Timing::Due(days)
                    } else {
                        Timing::Later(self.today.saturating_add(days))
                    }
                });
            }
            return Timing::New;
        };
        if review.source == progress::Source::Diagnostic {
            return Timing::Read;
        }
        if review.independent()
            && self
                .book
                .anki
                .as_ref()
                .is_some_and(|a| a.owns(self.goal, item))
        {
            return Timing::Anki;
        }
        if let Format::Fluency { target_ms, .. } = item.format {
            return if review
                .drill
                .is_some_and(|d| d.fluent && d.target_ms == target_ms)
            {
                Timing::Read
            } else {
                Timing::Due(review.day.saturating_sub(self.today).min(0))
            };
        }
        if review.score == 1.0
            && matches!(
                review.guidance,
                Some(crate::exercise::Guidance::Worked | crate::exercise::Guidance::Faded)
            )
        {
            return if self.access.ready.contains(&item.node) {
                Timing::Read
            } else {
                Timing::Transfer
            };
        }
        let day = if let Some(day) = review.due() {
            day
        } else if review.independent() {
            let record = &self.f[&item.node];
            let days = sched::due_in(record, self.today, &SchedConfig::default());
            if days <= 0 {
                return Timing::Transfer;
            }
            self.today.saturating_add(days)
        } else {
            self.today
        };
        if day <= self.today {
            Timing::Due(day.saturating_sub(self.today))
        } else {
            Timing::Later(day)
        }
    }
}

pub(super) fn inventory(course: &Course, f: &Fluencies, book: &Notebook, today: i64) -> Inventory {
    let catalog = Catalog::new(course, f, book, today);
    let mut inv = Inventory {
        topics: course.graph.nodes.len(),
        demonstrated: catalog.access.ready.len(),
        activities: course.items.len(),
        ..Inventory::default()
    };
    let mut fresh = BTreeSet::new();
    let gradable: BTreeSet<_> = course
        .graph
        .nodes
        .iter()
        .filter(|n| n.gradable && crate::order::is_practicable_kind(n.kind))
        .map(|n| n.id.as_str())
        .collect();
    let mut performances = BTreeSet::new();
    for item in &course.items {
        if matches!(item.format, Format::Code { .. } | Format::Fluency { .. }) {
            performances.insert(item.node.as_str());
        }
        if book.notes.contains_key(&item.id) {
            inv.notes += 1;
        }
        let timing = catalog.timing(item);
        if !matches!(timing, Timing::Blocked) && book.starred.contains(&item.id) {
            inv.starred += 1;
        }
        match timing {
            Timing::Blocked => inv.blocked += 1,
            Timing::Read => (),
            Timing::Anki => inv.anki += 1,
            Timing::New => {
                inv.new += 1;
                if matches!(item.format, Format::Code { .. }) {
                    fresh.insert(item.node.clone());
                }
            }
            Timing::Due(_) => inv.due += 1,
            Timing::Later(day) => {
                inv.waiting += 1;
                inv.next_due = Some(inv.next_due.map_or(day, |old| old.min(day)));
            }
            Timing::Transfer => {
                inv.needs_variant.insert(item.node.clone());
            }
        }
        if matches!(item.format, Format::SelfCheck { .. })
            && !matches!(timing, Timing::Blocked)
            && !catalog.access.ready.contains(&item.node)
            && gradable.contains(item.node.as_str())
        {
            inv.needs_practice.insert(item.node.clone());
        }
    }
    inv.needs_variant.retain(|node| !fresh.contains(node));
    inv.needs_practice
        .retain(|node| !performances.contains(node.as_str()));
    inv
}

pub(super) fn select(
    course: &Course,
    f: &Fluencies,
    book: &Notebook,
    session: &Session,
    today: i64,
) -> Result<Turn, &'static str> {
    let count = session.results.len();
    let options = &session.options;
    let remaining = (options.minutes * 60).saturating_sub(session.spent().max(session.elapsed));
    if count >= options.size {
        return Err("activity_limit");
    }
    if remaining == 0 {
        return Err("time_budget");
    }
    let catalog = Catalog::new(course, f, book, today);
    let mut seen = BTreeMap::new();
    let mut retry = BTreeMap::new();
    for (i, r) in session.results.iter().enumerate() {
        let n = seen.entry(r.item.as_str()).or_insert(0usize);
        *n += 1;
        // Code has a Revise action on its feedback screen. Offering the
        // same workspace later would present the learner with their answer.
        if (r.kind == "fluency" && r.result != ResultKind::Skipped)
            || (r.result.retry() && r.kind != "code" && *n == 1)
        {
            retry.insert(r.item.as_str(), count - i - 1);
        } else {
            retry.remove(r.item.as_str());
        }
    }
    let last = session.results.last();
    // In a long backlog leave a place for new material every third turn.
    // The slot falls back to review when there is nothing new to study.
    let introduce = options.mode == Mode::Mix && count % 3 == 2;
    let mut candidates = Vec::new();
    let mut over = false;
    for (index, item) in course.items.iter().enumerate() {
        if options.topic.as_ref().is_some_and(|id| id != &item.node) {
            continue;
        }
        let timing = catalog.timing(item);
        if matches!(timing, Timing::Blocked) {
            continue;
        }
        let pin = book.starred.contains(&item.id);
        let is_lesson = matches!(item.format, Format::Lesson { .. });
        let same = last.is_some_and(|last| last.node == item.node);
        let after_lesson = same && last.is_some_and(|last| last.result == ResultKind::Read);
        let (priority, overdue, reason) = if let Some(gap) = retry.get(item.id.as_str()) {
            if matches!(item.format, Format::Fluency { .. }) {
                if !matches!(timing, Timing::Due(_)) {
                    continue;
                }
                // Rotate every available drill before repeating one. New
                // material still gets its slot in a mixed session.
                (
                    if *gap >= 2 { 2 } else { 6 },
                    -(*gap as i64),
                    "Build speed with another round.",
                )
            } else {
                (
                    if *gap >= 2 { 0 } else { 6 },
                    0,
                    "Try this once more on your own.",
                )
            }
        } else if seen.contains_key(item.id.as_str()) {
            continue;
        } else {
            match timing {
                Timing::Due(days) => (if introduce { 4 } else { 1 }, days, "This review is due."),
                _ if pin && options.mode == Mode::Review => (2, 0, "You starred this for review."),
                _ if options.mode == Mode::Review => continue,
                Timing::New if after_lesson && !is_lesson => {
                    (2, 0, "Try the idea you just studied.")
                }
                Timing::New if is_lesson => (3, 0, "Start with a worked example."),
                Timing::New => (3, 0, "A new question on an available topic."),
                _ if options.mode == Mode::Extra => {
                    (4, 0, "Extra practice outside your review schedule.")
                }
                _ => continue,
            }
        };
        if item.cost() > remaining && count > 0 {
            over = true;
            continue;
        }
        let too_long = item.cost() > remaining;
        // Teach new ideas in the author's order. Alternating topics is
        // useful on review, but would send a learner to the final challenge
        // in the middle of its introductory sequence.
        let same_review = same && !after_lesson && !matches!(timing, Timing::New);
        candidates.push((
            (
                too_long,
                priority,
                same_review,
                overdue,
                catalog.access.deferred.contains(&item.node),
                index,
            ),
            item,
            reason,
        ));
    }
    let (_, item, reason) = candidates.into_iter().min_by_key(|x| x.0).ok_or(if over {
        "time_budget"
    } else {
        "caught_up"
    })?;
    Ok(Turn {
        spelling_check: false,
        revisions: 0,
        id: item.id.clone(),
        fingerprint: item.fingerprint(),
        reason: reason.into(),
        draft: String::new(),
        hint_used: false,
        phase: Phase::Question,
        credit: None,
        output: None,
    })
}

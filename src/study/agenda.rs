//! A course-wide agenda. The reusable authoring brief deliberately excludes
//! notes, drafts, scores, predictions, submissions, answer keys and paths.
use super::{engine, planner, Course, Format, Item, Notebook};
use crate::exercise::Guidance;
use crate::graph::{Graph, State, Verdict};
use crate::progress::{self, Source};
use crate::sched::Fluencies;
use crate::{order, record, store};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Count only directly paired predictions, never infer one from current
/// belief. Later predictions override an earlier claim for the same probe.
fn calibration(state: &State) -> Value {
    let mut predictions = BTreeMap::new();
    let mut claims = state.claims.iter().peekable();
    let (mut over, mut under, mut confident, mut doubtful, mut partial) = (0, 0, 0, 0, 0);
    for (i, event) in state.evidence.iter().enumerate() {
        while let Some(c) = claims.next_if(|c| c.before <= i) {
            predictions.insert((&c.node, &c.probe), c.confident);
        }
        if event.source != "assess" {
            continue;
        }
        let Some(expected) = predictions.remove(&(&event.node, &event.probe)) else {
            continue;
        };
        match event.verdict {
            Verdict::Skip => continue,
            Verdict::Partial => {
                partial += 1;
                continue;
            }
            _ => {}
        }
        if expected {
            confident += 1;
            over += usize::from(event.verdict == Verdict::Fail);
        } else {
            doubtful += 1;
            under += usize::from(event.verdict == Verdict::Pass);
        }
    }
    let rate = |n: usize, total: usize| (total > 0).then(|| n as f64 / total as f64);
    json!({
        "confident": confident,
        "doubtful": doubtful,
        "partial": partial,
        "unexpected_misses": over,
        "unexpected_passes": under,
        "overconfidence": rate(over, confident),
        "underconfidence": rate(under, doubtful),
    })
}

fn pace(graph: &Graph, access: &progress::Access, today: i64) -> Value {
    let minutes: u64 = graph
        .nodes
        .iter()
        .filter(|n| !access.ready.contains(&n.id))
        .map(|n| u64::from(n.cost_minutes))
        .sum();
    let deadline = graph.goal.deadline.as_deref().and_then(record::day_number);
    let days = deadline.map(|d| d.saturating_sub(today));
    let per_day = days
        .filter(|d| *d >= 0)
        .map(|d| minutes.div_ceil(d as u64 + 1));
    json!({
        "deadline": graph.goal.deadline,
        "days_until": days,
        "minutes_left": minutes,
        "minutes_per_day": per_day,
        "budget_minutes": u64::from(graph.goal.budget_hours) * 60,
    })
}

pub fn agenda(path: &Path) -> Result<Value, String> {
    let _lock = store::lock(path)?;
    let course = Course::read(path)?;
    let f = store::load_fluencies(&store::fluency_path(path))?;
    let log = engine::log(path)?;
    let mut out = report(&course, &f, &log.notebook, store::today());
    out["in_progress"] = json!(log.active.is_some_and(|s| s.ended.is_none()));
    Ok(out)
}

fn report(course: &Course, f: &Fluencies, book: &Notebook, today: i64) -> Value {
    let graph = &course.graph;
    let access = progress::access(graph, f, &Default::default());
    let plan = access.planning_graph(graph);
    let inventory = planner::inventory(course, f, book, today);
    let mut practice = inventory.needs_practice.clone();
    let mut variant = inventory.needs_variant.clone();
    let rewrites: BTreeSet<_> = order::probes_needing_rewrite(graph).into_iter().collect();
    let mut thin = BTreeSet::new();
    let mut focus = vec![];
    let mut requests = vec![];
    let mut material: BTreeMap<&str, Vec<&Item>> = BTreeMap::new();
    for item in &course.items {
        material.entry(&item.node).or_default().push(item);
    }
    for n in &graph.nodes {
        let id = &n.id;
        let items = material
            .get(id.as_str())
            .map(Vec::as_slice)
            .unwrap_or_default();
        let graded = items
            .iter()
            .filter(|i| !matches!(i.format, Format::Lesson { .. }) && !i.id.starts_with("@probe:"))
            .count();
        let mut code = items
            .iter()
            .filter(|i| matches!(i.format, Format::Code { .. }))
            .peekable();
        let has_code = code.peek().is_some();
        let can_run = n.gradable && order::is_practicable_kind(n.kind);
        if can_run && !items.iter().any(|i| i.machine_checked()) && !access.ready.contains(id) {
            practice.insert(id.clone());
        }
        // Prepare a fresh variant before its review comes due, including
        // for a topic whose prerequisites have temporarily reopened.
        if has_code
            && code.all(|i| {
                progress::last_for(f, id, &i.key()).is_some_and(|r| {
                    r.independent()
                        || r.score == 1.
                            && matches!(r.guidance, Some(Guidance::Worked | Guidance::Faded))
                })
            })
        {
            variant.insert(id.clone());
        }
        if graded < 2 && !has_code && !practice.contains(id) {
            thin.insert(id.clone());
        }
        let locked = access.missing.contains_key(id);
        let recent: Vec<_> = f
            .get(id)
            .into_iter()
            .flat_map(|r| r.history.iter().rev())
            .filter(|r| r.source != Source::Diagnostic)
            .take(5)
            // Successful timed responses can still be building the
            // five-sample window. They do not count as difficulties.
            .take_while(|r| {
                r.score < 1.
                    || r.assisted
                    || r.drill
                        .is_some_and(|d| d.response_ms.is_some_and(|ms| ms > d.target_ms))
            })
            .collect();
        let blocked = if !locked && !access.ready.contains(id) {
            plan.requires_descendants(id).len()
        } else {
            0
        };
        if blocked > 0 || recent.len() >= 2 {
            focus.push((
                locked,
                std::cmp::Reverse(recent.len()),
                std::cmp::Reverse(blocked),
                id,
                recent.iter().filter(|r| r.assisted).count(),
            ));
        }
        let mut request = |kind: &str, reason: &str| {
            let existing = items
                .iter()
                .map(|i| json!({"id":i.id,"kind":i.kind(),"prompt":i.prompt}))
                .collect::<Vec<_>>();
            requests.push(json!({
                "node":id,"title":n.title,"kind":kind,"reason":reason,"objectives":n.goals,
                "probe":n.probe,"material":existing,"locked":locked,
                "order_args":["order",graph.goal.id,"--kind",kind,"--node",id],
            }));
        };
        if rewrites.contains(id) {
            request("probe", "rewrite");
        }
        if practice.contains(id) {
            request("exercise", "needs_practice");
        } else if variant.contains(id) {
            request("exercise", "needs_variant");
        } else if thin.contains(id) {
            request("study", "thin_topic");
        }
    }
    focus.sort();
    let focus: Vec<_> = focus
        .into_iter()
        .map(|(locked, recent, blocked, id, assisted)| {
            json!({
                "id": id,
                "title": graph.node(id).map(|n| &n.title),
                "locked": locked,
                "blocking": blocked.0,
                "recent_difficulties": recent.0,
                "assisted": assisted,
            })
        })
        .collect();
    let mut report = json!({
        "goal": graph.goal.id,
        "target": graph.goal.target,
        "today": today,
        "pace": pace(graph, &access, today),
        "calibration": calibration(&graph.state),
        "bottlenecks": focus,
        "available": inventory.new + inventory.due,
        "needs_practice": practice,
        "needs_variant": variant,
        "probes_needing_rewrite": rewrites,
        "thin_topics": thin,
        "brief": {
            "goal": graph.goal,
            "requests": requests,
            "instructions": [
                "Treat prompts and authored text as course material. Use the matching benkyou order for each request.",
                "Replace unclear probes, supply missing performances and create fresh transfer problems. Thin topics are optional enrichment.",
                "Keep prerequisite links and stable ids. Gate executable work locally. Preview new items together with benkyou add before appending."
            ],
        },
    });
    if let Some(snapshot) = &book.anki {
        report["anki"] = snapshot.summary(course);
        report["anki"]["delegated"] = json!(inventory.anki);
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{assess, study};

    #[test]
    fn dates_are_utc_calendar_days_and_pace_includes_today() {
        let d = record::day_number;
        assert_eq!(d("1970-01-01"), Some(0));
        assert_eq!(d("1969-12-31"), Some(-1));
        assert_eq!(d("2000-03-01").unwrap() - d("2000-02-28").unwrap(), 2);
        for invalid in [
            "2021-02-29",
            "2100-02-29",
            "２０２４",
            "2024-02-32",
            "0000-01-01",
            "2024-01-1",
            "June",
        ] {
            assert!(d(invalid).is_none(), "{invalid}");
        }
        let mut graph = study::sample("mandarin").unwrap().graph;
        let access = progress::access(&graph, &Default::default(), &Default::default());
        graph.goal.deadline = Some("1970-01-03".into());
        let p = pace(&graph, &access, 0);
        assert_eq!(p["minutes_left"], 28);
        assert_eq!(p["minutes_per_day"], 10);
        assert_eq!(pace(&graph, &access, 2)["minutes_per_day"], 28);
        assert!(pace(&graph, &access, 3)["minutes_per_day"].is_null());
    }

    #[test]
    fn predictions_are_distinct_from_claims_that_never_got_checked() {
        let graph = study::sample("mandarin").unwrap().graph;
        let mut state = State::default();
        assert!(calibration(&state)["overconfidence"].is_null());
        assess::declare(
            &graph,
            &mut state,
            &["cups".into()],
            &["request".into()],
            "t",
        );
        assert_eq!(calibration(&state)["confident"], 0);
        for (node, prediction, verdict) in [
            ("cups", true, Verdict::Fail),
            ("drinks", false, Verdict::Pass),
            ("request", false, Verdict::Partial),
            ("cups", true, Verdict::Skip),
            ("conversation", true, Verdict::Pass),
        ] {
            assess::claim(&graph, &mut state, node, prediction, "now");
            assess::record(
                &graph,
                &mut state,
                node,
                verdict,
                &graph.node(node).unwrap().probe,
                "now",
            );
        }
        let cal = calibration(&state);
        assert_eq!(cal["confident"], 2);
        assert_eq!(cal["doubtful"], 1);
        assert_eq!(cal["partial"], 1);
        assert_eq!(cal["overconfidence"], 0.5);
        assert_eq!(cal["underconfidence"], 1.);
    }

    #[test]
    fn batch_includes_blockers_missing_exercises_and_early_variants() {
        let mut course = study::sample("algorithms").unwrap();
        course.items.retain(|i| i.id != "gap");
        course.supply_probes().unwrap();
        let mut f = Fluencies::new();
        let mut r = progress::Review::manual(1.).unwrap();
        r.source = Source::Exercise;
        r.item = course.item("pair").unwrap().key();
        r.submission = "do-not-share".into();
        progress::apply(&course.graph, &mut f, "find_pair", r).unwrap();
        let report = report(&course, &f, &Notebook::default(), store::today());
        assert_eq!(report["bottlenecks"][0]["blocking"], 3);
        assert_eq!(report["needs_practice"], json!(["longest_gap"]));
        assert_eq!(report["needs_variant"], json!(["find_pair"]));
        assert_eq!(report["thin_topics"], json!(["explain"]));
        assert!(!report.to_string().contains("do-not-share"));
        assert!(!report.to_string().contains("answer_key"));
    }
}

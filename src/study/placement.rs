//! Browser and CLI placement share assess's priors, closure and stopping
//! rules. A written answer stays in the learner's tab. Only the verdict,
//! optional prediction and question enter the assessment log.
use crate::assess::{self, AssessConfig, Step};
use crate::graph::{EdgeType, Graph, Kind, Verdict};
use crate::sched::Fluencies;
use crate::{digest, progress, store};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;

#[derive(Deserialize)]
pub(super) struct Request {
    revision: String,
    #[serde(flatten)]
    change: Change,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Change {
    Seed {
        known: Vec<String>,
        unknown: Vec<String>,
    },
    Compare {
        node: String,
    },
    Record {
        node: String,
        verdict: Verdict,
        prediction: Option<bool>,
    },
}

pub(super) fn useful(graph: &Graph) -> bool {
    graph.nodes.len() >= 2
        && graph.edges.iter().any(|e| e.ty == EdgeType::Requires)
        && graph.nodes.iter().any(|n| !n.probe.trim().is_empty())
}

fn revision(graph: &Graph, f: &Fluencies) -> String {
    digest::hash(&serde_json::to_vec(&(graph, f)).expect("assessment snapshot"))
}

fn view(graph: &Graph, f: &Fluencies, busy: bool) -> Value {
    let access = progress::access(graph, f, &Default::default());
    let plan = access.planning_graph(graph);
    let mut interview = graph.interview().into_owned();
    let asked = assess::asked_current(&interview);
    assess::include_practice(&mut interview.state, &access.ready);
    let (known, unknown, remaining) = interview.counts();
    let cfg = AssessConfig::default();
    let mut rows = Vec::new();
    let mut needs_performance = vec![];
    for n in &graph.nodes {
        let status = if access.ready.contains(&n.id) {
            "demonstrated"
        } else if graph.state.known.contains(&n.id) {
            if matches!(n.kind, Kind::Skill | Kind::Tool) {
                needs_performance.push(&n.id);
            }
            "assessed"
        } else if graph.state.unknown.contains(&n.id) {
            "unknown"
        } else if asked.contains(&n.id) || f.get(&n.id).is_some_and(|r| r.attempts > 0) {
            "practiced"
        } else {
            "open"
        };
        rows.push(json!({"id":n.id,"title":n.title,"kind":n.kind,"status":status}));
    }
    let mut out = json!({
        "target":graph.goal.target,"revision":revision(graph,f),
        "topics":rows,"asked":asked.len(),"limit":cfg.max_questions,"known":known,"unknown":unknown,"remaining":remaining,
        "demonstrated": access.ready.len(), "can_do":plan.inner_fringe(&access.ready),
        "ready_for":plan.outer_fringe(&access.ready),"needs_performance":needs_performance,
        "in_progress":busy,"started":!asked.is_empty()||!graph.state.claims.is_empty(),
        "skipped":crate::order::probes_needing_rewrite(graph),
    });
    match assess::next_step(&interview, &interview.state, &asked, &cfg) {
        Step::Stop(reason) => out["stop"] = json!(reason),
        Step::Ask(q) => {
            let node = graph.node(&q.node).expect("selected current question");
            let unresolved = |id: &&String| {
                !interview.state.known.contains(*id) && !interview.state.unknown.contains(*id)
            };
            let ancestors = interview
                .requires_ancestors(&q.node)
                .iter()
                .filter(unresolved)
                .count();
            let descendants = interview
                .requires_descendants(&q.node)
                .iter()
                .filter(unresolved)
                .count();
            out["question"] = json!({"node":q.node,"title":node.title,"kind":node.kind,
                "probe":q.probe,"gain":q.gain,"ancestors":ancestors,"descendants":descendants,
                "reask":graph.state.reask.as_ref()==Some(&q.node)});
        }
    }
    out
}

pub fn placement(path: &Path) -> Result<Value, String> {
    interview(path, None)
}

pub(super) fn interview(path: &Path, req: Option<Request>) -> Result<Value, String> {
    let _guard = store::lock(path)?;
    let mut graph = store::load_graph(path)?;
    let mut f = store::load_fluencies(&store::fluency_path(path))?;
    let busy = super::engine::log(path)?
        .active
        .is_some_and(|s| s.ended.is_none());
    if let Some(req) = req {
        if busy {
            return Err("Finish the current session before changing placement.".into());
        }
        super::recover_pending(path, &graph, &mut f)?;
        if req.revision != revision(&graph, &f) {
            return Err("Placement changed in another tab or terminal. Reload to resume.".into());
        }
        let current = |node: &str| {
            if view(&graph, &f, false)["question"]["node"] != node {
                return Err("Answer the current placement question.");
            }
            graph.node(node).ok_or("unknown topic")
        };
        let mut state = graph.state.clone();
        let now = store::now_iso();
        match req.change {
            Change::Compare { node } => {
                // Revealing the guide is read-only. Only a subsequent
                // judgement counts, and no scratch response is collected.
                let n = current(&node)?;
                return Ok(json!({"goals": n.goals, "answer": n.probe_answer}));
            }
            Change::Seed { known, unknown } => {
                let ready = progress::ready(&graph, &f);
                if known.iter().chain(&unknown).any(|id| {
                    ready.contains(id)
                        || state.known.contains(id)
                        || state.unknown.contains(id)
                        || f.get(id).is_some_and(|r| r.attempts > 0)
                }) {
                    return Err(
                        "Choose only topics that have not yet been assessed or practiced.".into(),
                    );
                }
                let report = assess::declare(&graph, &mut state, &known, &unknown, &now);
                if !report.retracted.is_empty()
                    || !report.conflicts.is_empty()
                    || !report.missing.is_empty()
                    || state
                        .unknown
                        .iter()
                        .any(|id| ready.contains(id) && !graph.state.unknown.contains(id))
                {
                    return Err("These choices conflict with a prerequisite or existing evidence. Leave uncertain topics undecided.".into());
                }
            }
            Change::Record {
                node,
                verdict,
                prediction,
            } => {
                let n = current(&node)?;
                if let Some(confident) = prediction.filter(|_| verdict != Verdict::Skip) {
                    assess::claim(&graph, &mut state, &node, confident, &now);
                }
                assess::record(&graph, &mut state, &node, verdict, &n.probe, &now);
            }
        }
        graph.state = state;
        store::save_graph(path, &graph)?;
    }
    Ok(view(&graph, &f, busy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::study::{self, Action, Runner};
    fn change(path: &Path, info: &Value, mut edit: Value) -> Result<Value, String> {
        edit["revision"] = info["revision"].clone();
        interview(path, Some(serde_json::from_value(edit).unwrap()))
    }

    #[test]
    fn comparing_releases_only_the_current_guide_without_a_grade_or_a_write() {
        let scratch = store::Scratch::new(&std::env::temp_dir()).unwrap();
        let path = &scratch.path().join("guide.json");
        let mut course = study::sample("mandarin").unwrap();
        let key = "Only after comparison";
        for node in &mut course.graph.nodes {
            node.probe_answer = Some(key.into());
        }
        store::save_json(path, &course).unwrap();
        let original = std::fs::read(path).unwrap();
        let before = placement(path).unwrap();
        assert!(!before.to_string().contains(key));
        assert!(!study::agenda(path).unwrap()["brief"]
            .to_string()
            .contains(key));
        let check = json!({"action":"compare","node":"cups"});
        let guide = change(path, &before, check.clone()).unwrap();
        assert_eq!(guide["answer"], key);
        assert_eq!(
            guide["goals"][0],
            course.graph.node("cups").unwrap().goals[0]
        );
        assert_eq!(std::fs::read(path).unwrap(), original);
        assert_eq!(placement(path).unwrap(), before);
        assert!(change(path, &before, json!({"action":"compare","node":"drinks"})).is_err());
        change(
            path,
            &before,
            json!({"action":"record","node":"cups","verdict":"fail"}),
        )
        .unwrap();
        assert!(change(path, &before, check).is_err());
    }

    #[test]
    fn triage_is_asymmetric_and_stale_or_invalid_results_are_rejected() {
        let scratch = store::Scratch::new(&std::env::temp_dir()).unwrap();
        let path = &scratch.path().join("lesson.json");
        store::save_json(path, &study::sample("mandarin").unwrap()).unwrap();
        let before = placement(path).unwrap();
        assert_eq!(before["question"]["node"], "cups");
        assert_eq!(before["question"]["ancestors"], 1);
        assert_eq!(before["question"]["descendants"], 2);
        assert!(change(
            path,
            &before,
            json!({"action":"seed","known":["request"],"unknown":["drinks"]})
        )
        .is_err());
        let seeded = change(
            path,
            &before,
            json!({"action":"seed","known":["request"],"unknown":["conversation"]}),
        )
        .unwrap();
        assert_eq!(seeded["known"], 0);
        assert_eq!(seeded["unknown"], 1);
        assert_eq!(seeded["question"]["node"], "request");
        assert!(change(
            path,
            &seeded,
            json!({"action":"record","node":"cups","verdict":"pass"})
        )
        .is_err());
        let result = json!({"action":"record","node":"request","verdict":"pass"});
        let done = change(path, &seeded, result.clone()).unwrap();
        assert!(change(path, &seeded, result)
            .unwrap_err()
            .contains("changed"));
        assert_eq!(done["demonstrated"], 2);
        assert_eq!(done["needs_performance"], json!(["request"]));
        assert_eq!(done["ready_for"], json!(["request"]));
        assert_eq!(done["stop"], "complete");
        assert!(!store::fluency_path(path).exists());
        let public = study::export(path).unwrap();
        assert!(public.graph.state.claims.is_empty());
        assert!(public.graph.state.evidence.is_empty());
        let first =
            study::act(path, study::Request::new(Action::Open), &Runner::default()).unwrap();
        assert_eq!(first["prompt"]["id"], "request-example");
        assert!(change(
            path,
            &done,
            json!({"action":"seed","known":[],"unknown":[]})
        )
        .unwrap_err()
        .contains("Finish"));
    }

    #[test]
    fn skipping_a_probe_does_not_mark_its_topic_unknown() {
        let scratch = store::Scratch::new(&std::env::temp_dir()).unwrap();
        let path = &scratch.path().join("lesson.json");
        store::save_json(path, &study::sample("mandarin").unwrap()).unwrap();
        let before = placement(path).unwrap();
        let skipped = change(
            path,
            &before,
            json!({"action":"record","node":"cups","verdict":"skip","prediction":false}),
        )
        .unwrap();
        assert_eq!(skipped["skipped"], json!(["cups"]));
        assert_eq!(skipped["remaining"], 4);
        assert!(store::load_graph(path).unwrap().state.claims.is_empty());
        let fail = change(
            path,
            &skipped,
            json!({"action":"record","node":skipped["question"]["node"],"verdict":"fail"}),
        )
        .unwrap();
        assert!(fail["unknown"].as_u64().unwrap() > 0);
    }

    #[test]
    fn whole_topic_inference_stops_at_a_partial_requirement() {
        let mut graph = study::sample("algorithms").unwrap().graph;
        graph.edges[0].needs_goals = vec![0];
        let mut state = graph.state.clone();
        assess::record(
            &graph,
            &mut state,
            "find_pair",
            Verdict::Pass,
            "solve",
            "now",
        );
        assert!(state.known.contains("find_pair"));
        assert!(!state.known.contains("trace"));
        graph.state = state;
        assert!(graph.validate(0., 20).reopened.is_empty());
    }
}

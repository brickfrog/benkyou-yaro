//! Direct evidence shared by the interview, practice commands and study room.
//! Exercise identity is the gated digest. A study item keeps its authored id
//! across wording changes. Only the local session draft needs the raw answer.

use crate::exercise::Guidance;
use crate::graph::{EdgeType, Graph, Kind, Node, NodeId};
use crate::sched::{self, Fluencies, Fluency, SchedConfig};
use crate::store;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Exercise,
    Checked,
    SelfRated,
    Diagnostic,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Review {
    pub item: String,
    pub submission: String,
    pub source: Source,
    pub day: i64,
    pub score: f32,
    pub assisted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guidance: Option<Guidance>,
    /// Short retrieval intervals for individual questions. Executable work
    /// and manual performances instead use concept-level review dates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval: Option<u32>,
    /// Early optional practice keeps the previously scheduled date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled: Option<i64>,
}

impl Review {
    pub fn independent(&self) -> bool {
        self.score == 1.0 && !self.assisted && self.source != Source::Diagnostic
    }

    pub fn due(&self) -> Option<i64> {
        self.scheduled.or_else(|| {
            self.interval
                .map(|days| self.day.saturating_add(i64::from(days)))
        })
    }

    pub fn manual(score: f32) -> Result<Self, String> {
        Ok(Self {
            source: Source::Manual,
            item: "manual".into(),
            submission: store::nonce()?,
            day: store::today(),
            score,
            assisted: false,
            guidance: None,
            interval: None,
            scheduled: None,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Credit {
    pub node: NodeId,
    pub score: f32,
    pub mastery: f32,
    pub also_credited: BTreeSet<NodeId>,
    pub counted: bool,
    pub demonstrated: bool,
    pub source: Source,
    pub assisted: bool,
    pub due_day: Option<i64>,
}

pub fn proven(f: &Fluency, cfg: &SchedConfig) -> bool {
    f.attempts > 0
        && f.mastery >= cfg.target
        && latest_attempt(f).map_or(f.best_score >= 1.0, Review::independent)
}

/// A diagnostic records a learner's reflection without replacing the evidence
/// of a checked performance, including its review date.
pub fn latest_attempt(f: &Fluency) -> Option<&Review> {
    f.history
        .iter()
        .rev()
        .find(|r| r.source != Source::Diagnostic)
}

/// An assessed fact can be assumed immediately. A performance needs a
/// successful attempt. A later direct miss supersedes the interview.
pub fn satisfied(graph: &Graph, f: &Fluencies, id: &str, cfg: &SchedConfig) -> bool {
    let Some(node) = graph.node(id) else {
        return false;
    };
    decision(graph, f, node, cfg)
}

fn decision(graph: &Graph, f: &Fluencies, node: &Node, cfg: &SchedConfig) -> bool {
    let id = &node.id;
    if let Some(record) = f.get(id).filter(|r| r.attempts > 0) {
        return proven(record, cfg);
    }
    matches!(node.kind, Kind::Concept | Kind::Context | Kind::Fact)
        && graph.state.known.contains(id)
        && !graph.state.unknown.contains(id)
}

/// The same closed set feeds fringe, plan and the assumptions on agent orders.
/// Compute it without mutating or fabricating assessment evidence.
pub fn ready(graph: &Graph, f: &Fluencies) -> BTreeSet<NodeId> {
    ready_with(graph, f, &SchedConfig::default())
}

/// With a prerequisite-closed ready set, a single pass over direct edges
/// finds all unavailable topics, even on long chains.
pub(crate) fn locked<'a>(graph: &'a Graph, ready: &BTreeSet<NodeId>) -> BTreeSet<&'a str> {
    graph
        .edges
        .iter()
        .filter(|e| e.ty == EdgeType::Requires && !ready.contains(&e.from))
        .map(|e| e.to.as_str())
        .collect()
}

/// Propagate each unmet prerequisite once. A large flat study set should
/// not need one full traversal of the graph per question and keystroke.
pub(crate) fn ready_with(graph: &Graph, f: &Fluencies, cfg: &SchedConfig) -> BTreeSet<NodeId> {
    let mut eligible: BTreeSet<_> = graph
        .nodes
        .iter()
        .filter(|n| decision(graph, f, n, cfg))
        .map(|n| n.id.clone())
        .collect();
    let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut missing = Vec::new();
    for edge in &graph.edges {
        if edge.ty == EdgeType::Requires {
            children.entry(&edge.from).or_default().push(&edge.to);
            if !eligible.contains(&edge.from) {
                missing.push(edge.from.as_str());
            }
        }
    }
    while let Some(id) = missing.pop() {
        if let Some(dependents) = children.remove(id) {
            for child in dependents {
                if eligible.remove(child) {
                    missing.push(child);
                }
            }
        }
    }
    eligible
}

pub fn last_for<'a>(f: &'a Fluencies, node: &str, item: &str) -> Option<&'a Review> {
    f.get(node)?.history.iter().rev().find(|r| r.item == item)
}

/// Caller holds the goal lock. Replaying a request after a lost response
/// cannot change evidence twice. Revising a failed program is allowed, but
/// solving an already-solved exercise cannot extend the review interval.
pub fn apply(
    graph: &Graph,
    f: &mut Fluencies,
    node: &str,
    mut review: Review,
) -> Result<Credit, String> {
    if !graph.contains(node) {
        return Err(format!("no node `{node}` in this graph"));
    }
    if !(0.0..=1.0).contains(&review.score) {
        return Err("score must be a finite number from 0 to 1".into());
    }
    let cfg = SchedConfig::default();
    let old = f.get(node);
    let recovery = review.source == Source::Exercise
        && review.independent()
        && old.is_some_and(|fl| {
            !proven(fl, &cfg)
                && fl
                    .history
                    .iter()
                    .any(|r| r.item == review.item && r.independent())
        });
    let duplicate = !recovery
        && old.is_some_and(|fl| {
            fl.history.iter().rev().any(|r| {
                r.item == review.item
                    && (r.submission == review.submission
                        || (review.source == Source::Exercise
                            && r.independent()
                            && review.independent()))
            })
        });
    let mut also_credited = BTreeSet::new();
    if !duplicate && review.source == Source::Diagnostic {
        f.entry(node.to_owned())
            .or_default()
            .history
            .push(review.clone());
    } else if !duplicate {
        if matches!(review.source, Source::Checked | Source::SelfRated) {
            let last = last_for(f, node, &review.item);
            review.interval = Some(if !review.independent() {
                0
            } else if let Some(prev) = last.filter(|r| r.independent()) {
                let days = prev.interval.unwrap_or(1);
                if prev.due().is_some_and(|due| due > review.day) {
                    review.scheduled = prev.due();
                    days
                } else {
                    match days {
                        0 => 1,
                        1 => 3,
                        2..=3 => 7,
                        _ => (days.saturating_mul(2)).min(90),
                    }
                }
            } else {
                1
            });
        }
        let previously_proven = old.is_some_and(|r| proven(r, &cfg));
        let score = if review.assisted {
            review.score.min(0.5)
        } else {
            review.score
        };
        also_credited = sched::record_attempt(graph, f, node, score, review.day, &cfg);
        let entry = f.get_mut(node).expect("recorded an existing node");
        // Partial marks and hints inform priority, never a longer first interval.
        if !review.independent() {
            entry.mastery = entry.mastery.min(cfg.target * 0.99);
        } else if !previously_proven {
            entry.mastery = cfg.target;
        }
        entry.history.push(review.clone());
    }
    let entry = &f[node];
    let demonstrated = proven(entry, &cfg);
    let due_day = last_for(f, node, &review.item)
        .and_then(Review::due)
        .or_else(|| {
            (demonstrated && review.source != Source::Diagnostic).then(|| {
                review
                    .day
                    .saturating_add(sched::due_in(entry, review.day, &cfg))
            })
        });
    Ok(Credit {
        node: node.to_owned(),
        score: review.score,
        mastery: entry.mastery,
        also_credited,
        counted: !duplicate,
        demonstrated,
        source: review.source,
        assisted: review.assisted,
        due_day,
    })
}

pub fn record(path: &Path, node: &str, review: Review) -> Result<Credit, String> {
    let _guard = store::lock(path)?;
    let graph = store::load_graph(path)?;
    let fpath = store::fluency_path(path);
    let mut fluencies = store::load_fluencies(&fpath)?;
    crate::study::recover_pending(path, &graph, &mut fluencies)?;
    let credit = apply(&graph, &mut fluencies, node, review)?;
    if credit.counted {
        store::save_fluencies(&fpath, &fluencies)?;
    }
    Ok(credit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::study;

    fn review(day: i64, item: &str, score: f32) -> Review {
        Review {
            item: item.into(),
            submission: format!("{day}-{score}"),
            source: Source::Checked,
            day,
            score,
            assisted: false,
            guidance: None,
            interval: None,
            scheduled: None,
        }
    }

    #[test]
    fn partial_credit_and_guidance_are_not_proof() {
        let graph = study::sample("algorithms").unwrap().graph;
        let mut f = Fluencies::new();
        apply(&graph, &mut f, "trace", review(0, "trace", 1.)).unwrap();
        let code = |day, score| Review {
            source: Source::Exercise,
            ..review(day, "digest", score)
        };
        for day in 1..=4 {
            let partial = apply(&graph, &mut f, "find_pair", code(day, 0.5)).unwrap();
            assert!(partial.counted && !partial.demonstrated && partial.mastery < 1.);
        }
        let guided = Review {
            assisted: true,
            guidance: Some(Guidance::Worked),
            ..code(5, 1.)
        };
        let p = apply(&graph, &mut f, "find_pair", guided).unwrap();
        assert!(!p.demonstrated);
        assert_eq!(ready(&graph, &f), BTreeSet::from(["trace".to_string()]));
        let success = apply(&graph, &mut f, "find_pair", code(6, 1.)).unwrap();
        assert!(success.demonstrated);
        for day in [6, 7, 8] {
            let repeat = apply(&graph, &mut f, "find_pair", code(day, 1.)).unwrap();
            assert!(!repeat.counted);
            assert_eq!(repeat.mastery, success.mastery);
            assert_eq!(repeat.due_day, success.due_day);
        }
        assert!(
            !apply(&graph, &mut f, "find_pair", code(9, 0.))
                .unwrap()
                .demonstrated
        );
        let recovered = apply(&graph, &mut f, "find_pair", code(10, 1.)).unwrap();
        assert!(recovered.demonstrated && recovered.counted);
        assert_eq!(recovered.mastery, 1.);
        assert_eq!(f["find_pair"].attempts, 8);
    }

    #[test]
    fn independent_review_dates_survive_interleaving_and_early_practice() {
        let graph = study::sample("mandarin").unwrap().graph;
        let f = &mut Fluencies::new();
        let mark = |f: &mut Fluencies, day, key: &str, score| {
            apply(&graph, f, "drinks", review(day, key, score)).unwrap()
        };
        assert_eq!(mark(f, 10, "tea", 1.).due_day, Some(11));
        assert_eq!(mark(f, 11, "tea", 1.).due_day, Some(14));
        assert_eq!(mark(f, 12, "tea", 1.).due_day, Some(14));
        assert_eq!(mark(f, 13, "coffee", 1.).due_day, Some(14));
        assert_eq!(mark(f, 14, "tea", 1.).due_day, Some(21));
        assert_eq!(sched::due_in(&f["drinks"], 14, &SchedConfig::default()), 0);
        assert_eq!(mark(f, 14, "coffee", 1.).due_day, Some(17));
        assert_eq!(sched::due_in(&f["drinks"], 14, &SchedConfig::default()), 3);
        assert_eq!(mark(f, 17, "coffee", 0.).due_day, Some(17));
        assert_eq!(mark(f, 17, "coffee", 1.).due_day, Some(18));
        assert_eq!(mark(f, 21, "tea", 1.).due_day, Some(35));
    }

    #[test]
    fn readiness_is_closed_and_every_ancestor_matters() {
        let mut graph = study::sample("mandarin").unwrap().graph;
        let mut f = Fluencies::new();
        graph.state.known.extend([
            "cups".to_string(),
            "drinks".to_string(),
            "request".to_string(),
        ]);
        assert_eq!(
            ready(&graph, &f).len(),
            2,
            "an interview cannot complete a performance"
        );
        apply(&graph, &mut f, "request", review(0, "request", 1.)).unwrap();
        assert_eq!(ready(&graph, &f).len(), 3);
        apply(&graph, &mut f, "drinks", review(1, "tea", 0.)).unwrap();
        assert!(ready(&graph, &f).is_empty());
        assert!(!sched::is_unlocked(
            &graph,
            &f,
            "conversation",
            &SchedConfig::default()
        ));
        apply(&graph, &mut f, "drinks", review(2, "tea", 1.)).unwrap();
        assert_eq!(ready(&graph, &f).len(), 3);
        assert_eq!(
            graph.state.evidence.len(),
            0,
            "practice is separate from interview evidence"
        );
    }

    #[test]
    fn reflecting_on_a_passed_program_preserves_its_evidence_and_date() {
        let graph = study::sample("algorithms").unwrap().graph;
        let mut f = Fluencies::new();
        let code = Review {
            source: Source::Exercise,
            ..review(10, "task", 1.)
        };
        let pass = apply(&graph, &mut f, "find_pair", code).unwrap();
        let diagnostic = Review {
            source: Source::Diagnostic,
            ..review(13, "reflect", 0.)
        };
        let follow = apply(&graph, &mut f, "find_pair", diagnostic).unwrap();
        assert_eq!(f["find_pair"].attempts, 1);
        assert_eq!(pass.mastery, follow.mastery);
        assert!(follow.demonstrated);
        assert_eq!(
            pass.due_day,
            Some(13 + sched::due_in(&f["find_pair"], 13, &SchedConfig::default()))
        );
    }

    #[test]
    fn invalid_scores_cannot_change_evidence() {
        let graph = study::sample("chemistry").unwrap().graph;
        let mut f = Fluencies::new();
        for score in [-0.1, 1.01, f32::NAN, f32::INFINITY] {
            assert!(apply(&graph, &mut f, "amount", review(1, "n", score)).is_err());
        }
        assert!(f.is_empty());
    }
}

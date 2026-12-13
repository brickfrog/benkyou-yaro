//! Direct evidence shared by the interview, practice commands and study room.
//! Exercise identity is the gated digest. A study item keeps its authored id
//! across wording changes. Only the local session draft needs the raw answer.

mod drill;
pub use drill::Drill;

use crate::exercise::Guidance;
use crate::fsrs::{Memory, Rating};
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
    /// Derived from independent synthesis practice. The original interval
    /// and the memory model always refer to a direct retrieval.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub implicit_days: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<Memory>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<Rating>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill: Option<Drill>,
}

fn is_zero(days: &u8) -> bool {
    *days == 0
}

impl Review {
    pub fn independent(&self) -> bool {
        self.score == 1.0
            && !self.assisted
            && self.source != Source::Diagnostic
            && self.drill.is_none_or(|d| d.fluent)
    }

    pub fn due(&self) -> Option<i64> {
        self.base_due()
            .map(|d| d.saturating_add(self.implicit_days.into()))
    }

    fn base_due(&self) -> Option<i64> {
        self.scheduled.or_else(|| {
            self.interval
                .map(|days| self.day.saturating_add(i64::from(days)))
        })
    }

    fn retrieval_rating(&self) -> Rating {
        if self.independent() {
            self.rating
                .filter(|&r| r == Rating::Easy)
                .unwrap_or(Rating::Good)
        } else if !self.assisted && self.rating == Some(Rating::Hard) {
            Rating::Hard
        } else {
            Rating::Again
        }
    }

    /// Old records keep their dates until the next retrieval. Approximate
    /// their stability using the old interval rather than starting over.
    fn prior_memory(&self) -> Memory {
        self.memory.unwrap_or_else(|| {
            let mut m = Memory::new(self.day, self.retrieval_rating());
            if let Some(days) = self.interval.filter(|&days| days > 0) {
                m.stability = days.into();
                if let Some(due) = self.scheduled {
                    m.day = m.day.min(due.saturating_sub(days.into()));
                }
            }
            m
        })
    }

    fn schedule(&mut self, previous: Option<&Review>) {
        let previous = previous.filter(|r| r.interval.is_some());
        let rating = self.retrieval_rating();
        let memory = if let Some(prev) = previous {
            let prior = prev.prior_memory();
            if self.independent()
                && prev.independent()
                && prev.due().is_some_and(|day| day > self.day)
            {
                self.scheduled = prev.base_due();
                self.implicit_days = prev.implicit_days;
                self.interval = prev.interval;
                self.memory = Some(prior);
                return;
            }
            let mut updated = prior.review(self.day, rating);
            // In this UI Hard means partial credit, so it cannot extend stability.
            if rating == Rating::Hard {
                updated.stability = updated.stability.min(prior.stability);
            }
            updated
        } else {
            Memory::new(self.day, rating)
        };
        self.memory = Some(memory);
        self.interval = Some(if self.independent() {
            memory.interval()
        } else {
            0
        });
        self.scheduled = None;
        self.implicit_days = 0;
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
            implicit_days: 0,
            memory: None,
            rating: None,
            drill: None,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<Rating>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill: Option<Drill>,
}

/// A successful synthesis can move a nearby review once by a fraction of
/// its direct interval. Repeated successes take the largest bonus, never
/// their sum. Neither a lapse nor overdue work can be hidden this way.
pub(crate) fn postpone(f: &mut Fluency, day: i64, fraction: f32) {
    let mut seen = BTreeSet::new();
    for r in f.history.iter_mut().rev() {
        if !seen.insert(&r.item) || !r.independent() {
            continue;
        }
        if let (Some(base), Some(days)) = (r.base_due(), r.interval) {
            let bonus = (days as f32 * fraction).round().clamp(0., 7.) as u8;
            if day > r.prior_memory().day
                && day <= base
                && base.saturating_sub(day) < i64::from(bonus)
            {
                r.implicit_days = r.implicit_days.max(bonus);
            }
        }
    }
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
        return proven(record, cfg) && node.checkpoints.iter().all(|id| checkpoint(record, id));
    }
    matches!(node.kind, Kind::Concept | Kind::Context | Kind::Fact)
        && graph.state.known.contains(id)
        && !graph.state.unknown.contains(id)
}

/// A manual performance grades the whole topic. A later check supersedes
/// that judgement for its own objective only.
fn checkpoint(record: &Fluency, id: &str) -> bool {
    record
        .history
        .iter()
        .rev()
        .find(|r| {
            r.source == Source::Manual
                || (r.source != Source::Diagnostic && r.item.strip_prefix("study:") == Some(id))
        })
        .is_some_and(Review::independent)
}

pub fn completed(node: &Node, f: &Fluencies) -> usize {
    f.get(&node.id).map_or(0, |r| {
        node.checkpoints
            .iter()
            .filter(|id| checkpoint(r, id))
            .count()
    })
}

/// A topic can be available without being demonstrated. An edge that
/// names just some objectives can be satisfied before the rest of the
/// parent, but only while that parent's own prerequisites still hold.
pub struct Access {
    pub ready: BTreeSet<NodeId>,
    pub missing: BTreeMap<NodeId, BTreeSet<NodeId>>,
    pub deferred: BTreeSet<NodeId>,
}

impl Access {
    /// Remove satisfied partial dependencies for algorithms that operate
    /// on whole topics. The stored graph and interview stay unchanged.
    pub fn planning_graph<'a>(&self, graph: &'a Graph) -> std::borrow::Cow<'a, Graph> {
        let mut copy = std::borrow::Cow::Borrowed(graph);
        if graph.edges.iter().any(|e| !e.needs_goals.is_empty()) {
            copy.to_mut().edges.retain(|e| {
                e.ty != EdgeType::Requires
                    || e.needs_goals.is_empty()
                    || self.ready.contains(&e.from)
                    || self
                        .missing
                        .get(&e.to)
                        .is_some_and(|ids| ids.contains(&e.from))
            });
        }
        copy
    }
}

pub fn ready(graph: &Graph, f: &Fluencies) -> BTreeSet<NodeId> {
    access(graph, f, &SchedConfig::default()).ready
}

pub fn access(graph: &Graph, f: &Fluencies, cfg: &SchedConfig) -> Access {
    let mut ready: BTreeSet<_> = graph
        .nodes
        .iter()
        .filter(|n| decision(graph, f, n, cfg))
        .map(|n| n.id.clone())
        .collect();
    let mut missing: BTreeMap<NodeId, BTreeSet<NodeId>> = BTreeMap::new();
    let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for edge in graph.edges.iter().filter(|e| e.ty == EdgeType::Requires) {
        children.entry(&edge.from).or_default().push(&edge.to);
        if ready.contains(&edge.from) {
            continue;
        }
        let partial = !edge.needs_goals.is_empty()
            && graph.node(&edge.from).is_some_and(|n| {
                f.get(&edge.from).is_some_and(|record| {
                    edge.needs_goals.iter().all(|&index| {
                        n.checkpoints
                            .get(index)
                            .is_some_and(|id| checkpoint(record, id))
                    })
                })
            });
        if !partial {
            missing
                .entry(edge.to.clone())
                .or_default()
                .insert(edge.from.clone());
        }
    }
    // Propagate every lock once, even through previously demonstrated topics.
    let mut queue: Vec<_> = missing.keys().cloned().collect();
    while let Some(id) = queue.pop() {
        ready.remove(&id);
        if let Some(dependents) = children.remove(id.as_str()) {
            for child in dependents {
                let blockers = missing.entry(child.into()).or_default();
                if blockers.is_empty() {
                    queue.push(child.into());
                }
                blockers.insert(id.clone());
            }
        }
    }
    let deferred = graph
        .edges
        .iter()
        .filter(|e| e.ty == EdgeType::Helps && !ready.contains(&e.from))
        .map(|e| e.to.clone())
        .collect();
    Access {
        ready,
        missing,
        deferred,
    }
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
        if let Some(drill) = review.drill {
            review.drill = Some(drill.measure(&review, old));
        } else if matches!(review.source, Source::Checked | Source::SelfRated) {
            review.schedule(last_for(f, node, &review.item));
        }
        let previously_proven = old.is_some_and(|r| proven(r, &cfg));
        let score = if review.assisted {
            review.score.min(0.5)
        } else {
            review.score
        };
        sched::record_direct(f, node, score, review.day, &cfg);
        let entry = f.get_mut(node).expect("recorded an existing node");
        // Partial marks and hints inform priority, never a longer first interval.
        if !review.independent() {
            entry.mastery = entry.mastery.min(cfg.target * 0.99);
        } else if !previously_proven {
            entry.mastery = cfg.target;
        }
        entry.history.push(review.clone());
        let topic = graph.node(node).expect("validated topic");
        if !topic.checkpoints.is_empty() {
            let count = topic
                .checkpoints
                .iter()
                .filter(|id| checkpoint(entry, id))
                .count();
            if count < topic.checkpoints.len() {
                entry.mastery = entry
                    .mastery
                    .min(cfg.target * count as f32 / topic.checkpoints.len() as f32);
            }
        }
        // An extra early retrieval or re-solving an old program cannot
        // push out another topic's reviews.
        if review.independent()
            && review.scheduled.is_none()
            && !recovery
            && satisfied(graph, f, node, &cfg)
        {
            also_credited = sched::credit_encompassed(graph, f, node, score, review.day, &cfg);
        }
    }
    let entry = &f[node];
    let demonstrated = satisfied(graph, f, node, &cfg);
    let drill = last_for(f, node, &review.item).and_then(|r| r.drill);
    let due_day = if let Some(drill) = drill {
        (!drill.fluent).then_some(review.day)
    } else {
        last_for(f, node, &review.item)
            .and_then(Review::due)
            .or_else(|| {
                (demonstrated && review.source != Source::Diagnostic).then(|| {
                    review
                        .day
                        .saturating_add(sched::due_in(entry, review.day, &cfg))
                })
            })
    };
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
        rating: review.rating,
        drill,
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
            implicit_days: 0,
            memory: None,
            rating: None,
            drill: None,
        }
    }

    #[test]
    fn partial_credit_and_guidance_are_not_proof() {
        let graph = study::sample("algorithms").unwrap().graph;
        let mut f = Fluencies::new();
        for id in ["study:trace-map", "study:order", "study:complement"] {
            apply(&graph, &mut f, "trace", review(0, id, 1.)).unwrap();
        }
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
        assert_eq!(mark(f, 10, "tea", 1.).due_day, Some(13));
        assert_eq!(mark(f, 11, "tea", 1.).due_day, Some(13));
        assert_eq!(mark(f, 12, "tea", 1.).due_day, Some(13));
        assert_eq!(mark(f, 13, "coffee", 1.).due_day, Some(16));
        assert_eq!(mark(f, 13, "tea", 1.).due_day, Some(24));
        assert_eq!(sched::due_in(&f["drinks"], 16, &SchedConfig::default()), 0);
        assert_eq!(mark(f, 16, "coffee", 1.).due_day, Some(27));
        assert_eq!(sched::due_in(&f["drinks"], 16, &SchedConfig::default()), 8);
        assert_eq!(mark(f, 17, "coffee", 0.).due_day, Some(17));
        assert_eq!(mark(f, 17, "coffee", 1.).due_day, Some(20));
        assert_eq!(mark(f, 26, "tea", 1.).due_day, Some(64));
        assert_eq!(mark(f, 80, "tea", 0.).due_day, Some(80));
        assert_eq!(mark(f, 80, "tea", 1.).due_day, Some(86));
    }

    #[test]
    fn ladder_dates_survive_upgrade_and_partial_ratings_never_prove_mastery() {
        let old: Review = serde_json::from_value(serde_json::json!({
            "source":"checked", "day":16, "item":"coffee", "score":1.,
            "submission":"legacy", "assisted":false, "interval":7, "scheduled":18
        }))
        .unwrap();
        let mut early = review(17, "coffee", 1.);
        early.schedule(Some(&old));
        assert_eq!(early.due(), Some(18));
        let memory = early.memory.unwrap();
        assert_eq!(memory.day, 11);
        assert_eq!(memory.stability, 7.);
        let mut on_time = review(18, "coffee", 1.);
        on_time.schedule(Some(&early));
        assert!(on_time.interval.unwrap() > 7);
        let graph = study::sample("mandarin").unwrap().graph;
        let mut f = Fluencies::new();
        for rating in [Rating::Again, Rating::Hard, Rating::Good, Rating::Easy] {
            let score = match rating {
                Rating::Again => 0.,
                Rating::Hard => 0.5,
                _ => 1.,
            };
            let r = Review {
                source: Source::SelfRated,
                rating: Some(rating),
                ..review(0, &format!("{rating:?}"), score)
            };
            let c = apply(&graph, &mut f, "cups", r).unwrap();
            assert_eq!(c.demonstrated, score == 1.);
            assert_eq!(
                c.due_day,
                Some(match rating {
                    Rating::Good => 3,
                    Rating::Easy => 16,
                    _ => 0,
                })
            );
        }
        let h = &f["cups"].history;
        assert!(h[1].memory.unwrap().stability > h[0].memory.unwrap().stability);
    }

    #[test]
    fn synthesis_gives_bounded_shortest_path_credit_only_to_retained_items() {
        let mut g = study::sample("mandarin").unwrap().graph;
        for e in &mut g.edges {
            e.ty = EdgeType::Encompasses;
        }
        let mut cycle = g.edges[0].clone();
        cycle.from = "request".into();
        cycle.to = "drinks".into();
        g.edges.push(cycle);
        let mut f = Fluencies::new();
        let mark = |f: &mut Fluencies, node, item, day, score, assisted| {
            apply(
                &g,
                f,
                node,
                Review {
                    assisted,
                    ..review(day, item, score)
                },
            )
            .unwrap()
        };
        for key in ["tea", "coffee"] {
            mark(&mut f, "drinks", key, 10, 1., false);
        }
        mark(&mut f, "drinks", "coffee", 11, 0., false);
        mark(&mut f, "cups", "measure", 10, 1., false);
        let due = |f: &Fluencies, node, item| last_for(f, node, item).unwrap().due().unwrap();
        assert!(mark(&mut f, "request", "a", 13, 1., true)
            .also_credited
            .is_empty());
        assert!(mark(&mut f, "request", "b", 13, 0., false)
            .also_credited
            .is_empty());
        assert_eq!(due(&f, "cups", "measure"), 13);
        mark(&mut f, "request", "study:assemble", 13, 1., false);
        assert_eq!(due(&f, "cups", "measure"), 13, "still missing a checkpoint");
        let pass = mark(&mut f, "request", "study:say-order", 13, 1., false);
        assert_eq!(
            pass.also_credited,
            BTreeSet::from(["drinks".into(), "cups".into()])
        );
        assert_eq!(due(&f, "cups", "measure"), 15);
        assert_eq!(due(&f, "drinks", "tea"), 14);
        assert_eq!(due(&f, "drinks", "coffee"), 11);
        mark(&mut f, "request", "c", 13, 1., false);
        assert!(mark(&mut f, "request", "c", 14, 1., false)
            .also_credited
            .is_empty());
        assert_eq!(due(&f, "cups", "measure"), 15);
        assert_eq!(f["cups"].attempts, 1);
        assert_eq!(f["cups"].history.len(), 1);
        assert_eq!(f["cups"].history[0].memory.unwrap().day, 10);
        assert!(!satisfied(&g, &f, "drinks", &SchedConfig::default()));
        mark(&mut f, "request", "d", 22, 1., false);
        assert_eq!(
            due(&f, "cups", "measure"),
            15,
            "overdue retrieval must remain due"
        );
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
        apply(
            &graph,
            &mut f,
            "request",
            Review {
                source: Source::Manual,
                ..review(0, "request", 1.)
            },
        )
        .unwrap();
        assert_eq!(ready(&graph, &f).len(), 3);
        apply(&graph, &mut f, "drinks", review(1, "study:tea-en", 0.)).unwrap();
        assert!(ready(&graph, &f).is_empty());
        assert!(!sched::is_unlocked(
            &graph,
            &f,
            "conversation",
            &SchedConfig::default()
        ));
        apply(&graph, &mut f, "drinks", review(2, "study:tea-en", 1.)).unwrap();
        assert!(ready(&graph, &f).is_empty());
        apply(
            &graph,
            &mut f,
            "drinks",
            review(2, "study:coffee-choice", 1.),
        )
        .unwrap();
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

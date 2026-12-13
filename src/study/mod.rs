//! One durable study session per goal. CLI and loopback UI share the same
//! transitions and projections. Only the browser requires a local server.
mod agenda;
mod author;
mod bundle;
mod cards;
mod coding;
mod engine;
mod import;
mod manage;
mod material;
mod placement;
mod planner;
mod samples;
mod spelling;
mod trash;
pub mod web;

pub use agenda::agenda;
pub use author::{check_repair, export, Addition};
pub use bundle::Bundle;
pub use cards::{anki, CardSync};
pub use coding::Runner;
pub(crate) use engine::recover_pending;
pub use engine::{act, check_focus, notebook, overview, topics};
pub use import::{TextFormat, TextOptions};
pub use material::{valid_name, Course, Format, Item};
pub use placement::placement;
pub use planner::ConceptPlan;
pub use samples::{sample, samples};

use crate::progress::{Credit, Source};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Copy, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Mix,
    Review,
    Extra,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Options {
    pub minutes: u32,
    pub size: usize,
    pub mode: Mode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topic: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            minutes: 20,
            size: 12,
            mode: Mode::Mix,
            topic: None,
        }
    }
}

impl Options {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=480).contains(&self.minutes) || !(1..=100).contains(&self.size) {
            return Err("choose 1–480 minutes and 1–100 activities".into());
        }
        if self.topic.as_ref().is_some_and(|s| s.trim().is_empty()) {
            return Err("a topic id cannot be empty".into());
        }
        Ok(())
    }
}

pub use crate::fsrs::Rating;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    Open,
    New,
    Save,
    Hint,
    Answer { answer: String },
    Reveal,
    Rate { rating: Rating },
    Run,
    Submit,
    Retry,
    Continue,
    Skip,
    Finish,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Edits {
    pub draft: Option<String>,
    pub note: Option<String>,
    pub starred: Option<bool>,
    pub files: BTreeMap<String, String>,
    pub elapsed: Option<u32>,
    pub response_ms: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Request {
    #[serde(flatten)]
    pub action: Action,
    #[serde(default)]
    pub revision: Option<String>,
    #[serde(default)]
    pub options: Options,
    #[serde(default)]
    pub edits: Edits,
}

impl Request {
    pub fn new(action: Action) -> Self {
        Self {
            action,
            revision: None,
            options: Options::default(),
            edits: Edits::default(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Default)]
struct Log {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending: Option<(String, crate::progress::Review)>,
    active: Option<Session>,
    notebook: Notebook,
    history: Vec<HistoryEntry>,
}

// A recap keeps prompts and outcomes only. Older sessions retain their
// counts without keeping a second permanent copy of every study item.
const RECENT: usize = 7;

#[derive(Debug, Serialize, Deserialize)]
struct HistoryEntry {
    #[serde(flatten)]
    summary: Summary,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    results: Vec<Outcome>,
}

#[derive(Debug, Serialize, Deserialize, Default)]
struct Notebook {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    anki: Option<cards::Snapshot>,
    notes: BTreeMap<String, String>,
    starred: BTreeSet<String>,
    read: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    prompts: BTreeMap<String, String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Session {
    id: String,
    version: u64,
    started: i64,
    options: Options,
    elapsed: u32,
    results: Vec<Outcome>,
    turn: Option<Turn>,
    ended: Option<i64>,
    stop: Option<String>,
}

impl Session {
    fn revision(&self) -> String {
        format!("{}-{}", self.id, self.version)
    }
    fn spent(&self) -> u32 {
        self.results.iter().map(|r| r.seconds).sum()
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Turn {
    #[serde(default)]
    spelling_check: bool,
    #[serde(default)]
    revisions: usize,
    id: String,
    fingerprint: String,
    reason: String,
    draft: String,
    hint_used: bool,
    phase: Phase,
    credit: Option<Credit>,
    output: Option<Value>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Question,
    Rating,
    Feedback,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Outcome {
    #[serde(default)]
    revisions: usize,
    item: String,
    node: String,
    title: String,
    prompt: String,
    kind: String,
    seconds: u32,
    result: ResultKind,
    score: Option<f32>,
    source: Option<Source>,
    due_day: Option<i64>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ResultKind {
    Read,
    Skipped,
    Correct,
    SelfRated,
    Assisted,
    Missed,
    Diagnostic,
}

impl ResultKind {
    fn retry(self) -> bool {
        matches!(self, Self::Missed | Self::Assisted)
    }
}

#[derive(Debug, Serialize, Deserialize, Default)]
struct Summary {
    #[serde(default)]
    revisions: usize,
    day: i64,
    activities: usize,
    correct: usize,
    self_rated: usize,
    missed: usize,
    assisted: usize,
    skipped: usize,
    read: usize,
    diagnostic: usize,
    elapsed: u32,
    estimated: u32,
}

impl Summary {
    fn of(s: &Session) -> Self {
        let mut summary = Self {
            day: s.ended.unwrap_or(s.started),
            activities: s.results.len(),
            elapsed: s.elapsed,
            estimated: s.spent(),
            ..Default::default()
        };
        for r in &s.results {
            summary.revisions += r.revisions;
            match r.result {
                ResultKind::Read => summary.read += 1,
                ResultKind::Skipped => summary.skipped += 1,
                ResultKind::Correct => summary.correct += 1,
                ResultKind::SelfRated => summary.self_rated += 1,
                ResultKind::Assisted => summary.assisted += 1,
                ResultKind::Missed => summary.missed += 1,
                ResultKind::Diagnostic => summary.diagnostic += 1,
            }
        }
        summary
    }
}

pub fn log_path(path: &Path) -> PathBuf {
    path.with_extension("session.json")
}

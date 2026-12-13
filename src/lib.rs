//! Benkyou runs local study sessions from a course or prerequisite graph.
//!
//! [`study`] coordinates prompts, evidence, review and resumable work.

pub mod anki;
pub mod assess;
pub mod attempt;
pub mod bank;
pub mod browser;
pub mod deps;
pub mod digest;
pub mod exercise;
pub mod fsrs;
pub mod gate;
pub mod graph;
pub mod order;
pub mod progress;
pub mod record;
pub mod run;
pub mod sched;
pub mod serve;
pub mod store;
pub mod study;

//! A short window for automaticity. Only an unaided, timed response
//! can contribute a successful sample. A slow answer can still be correct.
use super::{Fluency, Review};
use serde::{Deserialize, Serialize};

const WINDOW: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drill {
    pub target_ms: u32,
    pub response_ms: Option<u32>,
    pub samples: usize,
    pub timed_correct: usize,
    pub median_ms: Option<u32>,
    pub fluent: bool,
}

impl Drill {
    pub fn new(target_ms: u32, response_ms: Option<u32>) -> Self {
        Self {
            target_ms,
            response_ms,
            samples: 0,
            timed_correct: 0,
            median_ms: None,
            fluent: false,
        }
    }

    pub(super) fn measure(mut self, current: &Review, record: Option<&Fluency>) -> Self {
        let recent = record
            .into_iter()
            .flat_map(|f| f.history.iter().rev())
            .filter(|r| {
                r.item == current.item && r.drill.is_some_and(|d| d.target_ms == self.target_ms)
            });
        let window = std::iter::once(current).chain(recent).take(WINDOW);
        let mut times = Vec::with_capacity(WINDOW);
        self.samples = 0;
        for review in window {
            self.samples += 1;
            if review.score == 1. && !review.assisted {
                if let Some(ms) = review.drill.and_then(|d| d.response_ms) {
                    times.push(ms);
                }
            }
        }
        times.sort_unstable();
        self.timed_correct = times.len();
        self.median_ms = (!times.is_empty()).then(|| {
            let middle = times.len() / 2;
            if times.len() % 2 == 1 {
                times[middle]
            } else {
                let smaller = times[middle - 1];
                smaller + (times[middle] - smaller).div_ceil(2)
            }
        });
        self.fluent = self.samples == WINDOW
            && self.timed_correct >= 4
            && self.median_ms.is_some_and(|ms| ms <= self.target_ms)
            && current.score == 1.
            && !current.assisted
            && self.response_ms.is_some();
        self
    }
}

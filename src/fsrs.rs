//! Deterministic FSRS-5 memory model for short retrieval items.
//!
//! Default weights and equations from the [FSRS specification](https://github.com/open-spaced-repetition/awesome-fsrs/wiki/The-Algorithm#fsrs-5).
//! One day is a UTC date boundary. At 90% desired retention the interval
//! in days equals stability. Queue policy lives in `progress`.

use serde::{Deserialize, Serialize};

const W: [f64; 19] = [
    0.40255, 1.18385, 3.173, 15.69105, 7.1949, 0.5345, 1.4604, 0.0046, 1.54575, 0.1192, 1.01925,
    1.9395, 0.11, 0.29605, 2.2698, 0.2315, 2.9898, 0.51655, 0.6621,
];
const MAX_INTERVAL: u32 = 36_500;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rating {
    Again = 1,
    Hard,
    Good,
    Easy,
}

impl Rating {
    fn difficulty(self) -> f64 {
        (W[4] - (W[5] * (self as u8 - 1) as f64).exp() + 1.).clamp(1., 10.)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub day: i64,
    pub stability: f64,
    pub difficulty: f64,
}

impl Memory {
    pub fn new(day: i64, rating: Rating) -> Self {
        Self {
            day,
            stability: W[rating as usize - 1],
            difficulty: rating.difficulty(),
        }
    }

    pub fn interval(self) -> u32 {
        (self.stability.round_ties_even() as u32).clamp(1, MAX_INTERVAL)
    }

    pub fn review(self, day: i64, rating: Rating) -> Self {
        // Corrupt or hand-edited state must not poison future reviews.
        if !self.stability.is_finite()
            || self.stability <= 0.
            || !(1.0..=10.).contains(&self.difficulty)
        {
            return Self::new(day, rating);
        }
        let s = self.stability;
        let d = self.difficulty;
        let delta = rating as u8 as f64 - 3.;
        let damped = d - W[6] * delta * (10. - d) / 9.;
        let difficulty = W[7] * Rating::Easy.difficulty() + (1. - W[7]) * damped;
        let elapsed = day.saturating_sub(self.day);
        let stability = if elapsed <= 0 {
            s * (W[17] * (delta + W[18])).exp()
        } else {
            let recall = (1. + 19. / 81. * elapsed as f64 / s).powf(-0.5);
            if rating == Rating::Again {
                let long = W[11]
                    * d.powf(-W[12])
                    * ((s + 1.).powf(W[13]) - 1.)
                    * (W[14] * (1. - recall)).exp();
                long.min(s / (W[17] * W[18]).exp())
            } else {
                let factor = match rating {
                    Rating::Hard => W[15],
                    Rating::Easy => W[16],
                    _ => 1.,
                };
                let gain = W[8].exp()
                    * (11. - d)
                    * s.powf(-W[9])
                    * (W[10] * (1. - recall)).exp_m1()
                    * factor;
                s * (1. + gain)
            }
        };
        Self {
            day: day.max(self.day),
            stability: stability.clamp(0.01, MAX_INTERVAL as f64),
            difficulty: difficulty.clamp(1., 10.),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Memory, Rating::*};

    #[test]
    fn reference_trajectory_with_a_lapse_and_same_day_relearning() {
        // py-fsrs 5.1.3 with default weights and fuzzing disabled.
        let mut memory = Memory::new(10, Good);
        assert_eq!(memory.interval(), 3);
        for (day, rating, stability, difficulty, days) in [
            (13, Good, 10.73892584613159, 5.272967931287446, 11),
            (26, Good, 38.39644996427688, 5.263544986114632, 38),
            (80, Again, 4.296779024747158, 6.784232087673549, 4),
            (80, Good, 6.0488818271270945, 6.767857327381359, 6),
            (89, Easy, 50.15567029986767, 6.229501430790908, 50),
        ] {
            memory = memory.review(day, rating);
            assert!((memory.stability - stability).abs() < 1e-10);
            assert!((memory.difficulty - difficulty).abs() < 1e-10);
            assert_eq!(memory.interval(), days);
        }
        let hard = Memory::new(0, Good).review(3, Hard);
        assert!((hard.stability - 4.924511833379462).abs() < 1e-10);
        assert!((hard.difficulty - 6.0349502556102195).abs() < 1e-10);
    }

    #[test]
    fn repeated_lapses_and_extreme_dates_stay_bounded() {
        let mut memory = Memory::new(i64::MIN, Again);
        for _ in 0..200 {
            memory = memory.review(0, Again);
        }
        assert_eq!(memory.interval(), 1);
        for _ in 0..200 {
            memory = memory.review(i64::MAX, Easy);
        }
        assert!(memory.stability.is_finite());
        assert!((1.0..=10.).contains(&memory.difficulty));
        assert_eq!(memory.interval(), 36_500);
    }
}

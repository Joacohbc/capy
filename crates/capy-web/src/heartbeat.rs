//! Finds the browsers that left without closing their connection, like a phone that lost its network:
//! nothing else tells it, and an agent would go on seeing their screens.

use std::time::{Duration, Instant};

/// How long a connection can say nothing before it is asked.
const ASK_AFTER: Duration = Duration::from_secs(45);
/// Enough for the answer to come after what a slow network still has to take.
const ANSWER_WITHIN: Duration = Duration::from_secs(120);

/// How long a browser can be quiet.
#[derive(Clone, Copy)]
pub struct Patience {
    pub ask_after: Duration,
    pub answer_within: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self { ask_after: ASK_AFTER, answer_within: ANSWER_WITHIN }
    }
}

pub struct Heartbeat {
    patience: Patience,
    heard: Instant,
    asked: Option<Instant>,
}

#[derive(Debug, PartialEq)]
pub enum Beat {
    Ask,
    Gone,
    /// Nothing to do until then.
    Wait(Duration),
}

impl Heartbeat {
    pub fn new(now: Instant, patience: Patience) -> Self {
        Self { patience, heard: now, asked: None }
    }

    /// Something arrived, even a part of a long message.
    pub fn hear(&mut self, now: Instant) {
        (self.heard, self.asked) = (now, None);
    }

    /// It took a part of what was waiting for it, so it is there.
    pub fn took(&mut self, now: Instant) {
        if self.asked.is_none() {
            self.heard = now;
        }
    }

    /// `is_sending`: it did not take yet all that it was sent, so a question would wait behind it.
    pub fn beat(&mut self, now: Instant, is_sending: bool) -> Beat {
        let Patience { ask_after, answer_within } = self.patience;
        let (since, limit) = self.asked.map_or((self.heard, ask_after), |asked| (asked, answer_within));
        let left = limit.saturating_sub(now.saturating_duration_since(since));
        if !left.is_zero() {
            return Beat::Wait(left);
        }
        match self.asked {
            Some(_) => Beat::Gone,
            None if is_sending => match (ask_after + answer_within).saturating_sub(now.saturating_duration_since(self.heard)) {
                // It takes nothing of it: nobody is there.
                Duration::ZERO => Beat::Gone,
                left => Beat::Wait(left),
            },
            None => {
                self.asked = Some(now);
                Beat::Ask
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_who_is_quiet_and_lets_go_who_does_not_answer() {
        let start = Instant::now();
        let mut heart = Heartbeat::new(start, Patience::default());
        assert_eq!(heart.beat(start, false), Beat::Wait(ASK_AFTER));
        let asked = start + ASK_AFTER;
        assert_eq!(heart.beat(asked, false), Beat::Ask);
        assert_eq!(heart.beat(asked, false), Beat::Wait(ANSWER_WITHIN), "it asks once");
        heart.hear(asked + Duration::from_secs(1));
        assert_eq!(heart.beat(asked + Duration::from_secs(1), false), Beat::Wait(ASK_AFTER), "it answered");
        let again = asked + Duration::from_secs(1) + ASK_AFTER;
        assert_eq!(heart.beat(again, false), Beat::Ask);
        assert_eq!(heart.beat(again + ANSWER_WITHIN, true), Beat::Gone);
    }

    #[test]
    fn does_not_ask_who_is_still_taking_a_long_message() {
        let start = Instant::now();
        let mut heart = Heartbeat::new(start, Patience::default());
        for n in 1..9 {
            heart.took(start + ASK_AFTER * n);
            assert_eq!(heart.beat(start + ASK_AFTER * (n + 1), true), Beat::Wait(ANSWER_WITHIN));
        }
        assert_eq!(heart.beat(start + ASK_AFTER * 9, false), Beat::Ask);
    }

    #[test]
    fn lets_go_who_left_with_something_still_to_take() {
        let start = Instant::now();
        let mut heart = Heartbeat::new(start, Patience::default());
        assert_eq!(heart.beat(start + ASK_AFTER, true), Beat::Wait(ANSWER_WITHIN));
        assert_eq!(heart.beat(start + ASK_AFTER + ANSWER_WITHIN, true), Beat::Gone);
    }

    #[test]
    fn what_it_takes_is_not_the_answer_to_a_question() {
        let start = Instant::now();
        let mut heart = Heartbeat::new(start, Patience::default());
        assert_eq!(heart.beat(start + ASK_AFTER, false), Beat::Ask);
        heart.took(start + ASK_AFTER + ANSWER_WITHIN);
        assert_eq!(heart.beat(start + ASK_AFTER + ANSWER_WITHIN, true), Beat::Gone);
    }
}

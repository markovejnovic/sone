use std::time::{Duration, Instant};

use bitflags::bitflags;

use crate::command::Activity;

const RESUBSCRIBE_EVERY: Duration = Duration::from_mins(5);

const fn round_every(activity: Activity) -> Option<Duration> {
    match activity {
        Activity::Key => Some(Duration::from_secs(2)),
        Activity::Visible => Some(Duration::from_secs(10)),
        Activity::Hidden => None,
    }
}

const fn full_every(activity: Activity) -> Option<Duration> {
    match activity {
        Activity::Key => Some(Duration::from_secs(30)),
        Activity::Visible => Some(Duration::from_mins(1)),
        Activity::Hidden => None,
    }
}

bitflags! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Due: u8 {
        /// What changes most: volumes, transport and grouping.
        const ROUND = 1;
        const EVERYTHING = 1 << 1;
        const RESUBSCRIBE = 1 << 2;
    }
}

#[derive(Debug, Default)]
pub struct Poll {
    round: Option<Instant>,
    full: Option<Instant>,
    resubscribe: Option<Instant>,
}

impl Poll {
    pub fn start(&mut self, activity: Activity, now: Instant) {
        self.round = round_every(activity).map(|_| now);
        self.full = full_every(activity).map(|every| now + every);
        self.resubscribe = Some(now + RESUBSCRIBE_EVERY);
    }

    pub const fn stop(&mut self) {
        *self = Self {
            round: None,
            full: None,
            resubscribe: None,
        };
    }

    pub const fn is_polling(&self) -> bool {
        self.resubscribe.is_some()
    }

    pub fn set_activity(&mut self, activity: Activity, now: Instant) {
        if !self.is_polling() {
            return;
        }
        self.round =
            round_every(activity).map(|every| self.round.map_or(now, |next| next.min(now + every)));
        self.full = full_every(activity)
            .map(|every| self.full.map_or(now + every, |next| next.min(now + every)));
    }

    pub fn due(&mut self, activity: Activity, now: Instant) -> Due {
        let mut due = Due::empty();
        if let Some(at) = self.round
            && at <= now
        {
            due |= Due::ROUND;
            self.round = round_every(activity).map(|every| now + every);
        }
        if let Some(at) = self.full
            && at <= now
        {
            due |= Due::EVERYTHING;
            self.full = full_every(activity).map(|every| now + every);
        }
        if let Some(at) = self.resubscribe
            && at <= now
        {
            due |= Due::RESUBSCRIBE;
            self.resubscribe = Some(now + RESUBSCRIBE_EVERY);
        }
        due
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        [self.round, self.full, self.resubscribe]
            .into_iter()
            .flatten()
            .min()
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::key(Activity::Key, Some(2))]
    #[case::visible(Activity::Visible, Some(10))]
    #[case::hidden(Activity::Hidden, None)]
    fn rounds_follow_the_window(#[case] activity: Activity, #[case] every_s: Option<u64>) {
        let start = Instant::now();
        let mut poll = Poll::default();
        poll.start(activity, start);
        let first = poll.due(activity, start);
        assert_eq!(first.contains(Due::ROUND), every_s.is_some());
        let round = poll
            .next_deadline()
            .filter(|at| *at < start + Duration::from_secs(30));
        assert_eq!(round, every_s.map(|s| start + Duration::from_secs(s)));
    }

    #[rstest]
    fn becoming_key_polls_at_once() {
        let start = Instant::now();
        let mut poll = Poll::default();
        poll.start(Activity::Hidden, start);
        let later = start + Duration::from_secs(60);
        poll.set_activity(Activity::Key, later);
        assert!(poll.due(Activity::Key, later).contains(Due::ROUND));
    }

    #[rstest]
    #[case::key(Activity::Key, Some(30))]
    #[case::visible(Activity::Visible, Some(60))]
    #[case::hidden(Activity::Hidden, None)]
    fn full_snapshots_follow_the_window(#[case] activity: Activity, #[case] every_s: Option<u64>) {
        let start = Instant::now();
        let mut poll = Poll::default();
        poll.start(activity, start);
        let at = |s: u64| start + Duration::from_secs(s);
        let due = every_s.map(|s| poll.due(activity, at(s)).contains(Due::EVERYTHING));
        assert_eq!(due, every_s.map(|_| true));
        if let Some(s) = every_s {
            assert!(!poll.due(activity, at(s + 1)).contains(Due::EVERYTHING));
        }
    }

    #[rstest]
    fn stopped_polling_has_no_deadline() {
        let mut poll = Poll::default();
        poll.start(Activity::Key, Instant::now());
        poll.stop();
        assert_eq!((poll.is_polling(), poll.next_deadline()), (false, None));
    }
}

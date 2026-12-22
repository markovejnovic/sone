//! The polling cadence used while events are blocked.
//!
//! One round every 2 s while the window is key, every 10 s while it is visible, never while it
//! is hidden; the full snapshot every 30 s while key and every 60 s while visible; a fresh
//! SUBSCRIBE every 5 min, whose first NOTIFY switches events back to live and stops all of this.
//! A round reads what changes often (volume, mute, transport state, and the track of whatever
//! plays); the snapshot catches the rest (EQ, play mode, sleep timer, group mute).

use std::time::{Duration, Instant};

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

/// What a tick should do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Due {
    pub round: bool,
    pub full: bool,
    pub resubscribe: bool,
}

/// When each timer is next due; all `None` while events are live.
#[derive(Debug, Default)]
pub struct Poll {
    round: Option<Instant>,
    full: Option<Instant>,
    resubscribe: Option<Instant>,
}

impl Poll {
    /// Start polling; the first round is due now.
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

    /// The window changed; a faster cadence starts with a round now.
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
        let mut due = Due::default();
        if let Some(at) = self.round
            && at <= now
        {
            due.round = true;
            self.round = round_every(activity).map(|every| now + every);
        }
        if let Some(at) = self.full
            && at <= now
        {
            due.full = true;
            self.full = full_every(activity).map(|every| now + every);
        }
        if let Some(at) = self.resubscribe
            && at <= now
        {
            due.resubscribe = true;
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
        assert_eq!(first.round, every_s.is_some());
        let round = poll
            .next_deadline()
            .filter(|at| *at < start + Duration::from_secs(30));
        assert_eq!(round, every_s.map(|s| start + Duration::from_secs(s)));
    }

    #[test]
    fn becoming_key_polls_at_once() {
        let start = Instant::now();
        let mut poll = Poll::default();
        poll.start(Activity::Hidden, start);
        let later = start + Duration::from_secs(60);
        poll.set_activity(Activity::Key, later);
        assert!(poll.due(Activity::Key, later).round);
    }

    /// A visible window that is not key still sees the track title and play mode change: only
    /// the full snapshot reads them, so it must run there too, at a slower pace.
    #[rstest]
    #[case::key(Activity::Key, Some(30))]
    #[case::visible(Activity::Visible, Some(60))]
    #[case::hidden(Activity::Hidden, None)]
    fn full_snapshots_follow_the_window(#[case] activity: Activity, #[case] every_s: Option<u64>) {
        let start = Instant::now();
        let mut poll = Poll::default();
        poll.start(activity, start);
        let at = |s: u64| start + Duration::from_secs(s);
        let due = every_s.map(|s| poll.due(activity, at(s)).full);
        assert_eq!(due, every_s.map(|_| true));
        if let Some(s) = every_s {
            assert!(!poll.due(activity, at(s + 1)).full);
        }
    }

    #[test]
    fn stopped_polling_has_no_deadline() {
        let mut poll = Poll::default();
        poll.start(Activity::Key, Instant::now());
        poll.stop();
        assert_eq!((poll.is_polling(), poll.next_deadline()), (false, None));
    }
}

//! The optimistic layer the UI keeps over the household's confirmed state.
//!
//! A user change shows at once and keeps showing while its write is pending or in flight, and for
//! [`Overlay::QUIET`] after the last change, so the echo events that follow every write (14-47 ms
//! later) never move a control backwards mid-gesture. After that the device's value shows again;
//! normally the two are equal, and if another controller moved it the UI snaps once.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use crate::command::ControlKey;
use crate::model::{Level, PlayMode, Tone, Volume};

/// A control's value as the UI draws it.
///
/// Each value type converts both ways (`Shown::from(volume)`, `Volume::try_from(shown)`), so
/// [`Overlay::shown`] can take and return the control's own type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    Volume(Volume),
    Flag(bool),
    Tone(Tone),
    Level(Level),
    PlayMode(PlayMode),
}

/// A [`Shown`] of another kind than the one asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("an overlay value of another kind: {0:?}")]
pub struct ShownMismatch(pub Shown);

macro_rules! shown_kind {
    ($($variant:ident($ty:ty)),* $(,)?) => {$(
        impl From<$ty> for Shown {
            fn from(value: $ty) -> Self {
                Self::$variant(value)
            }
        }

        impl TryFrom<Shown> for $ty {
            type Error = ShownMismatch;

            fn try_from(shown: Shown) -> Result<Self, ShownMismatch> {
                match shown {
                    Shown::$variant(value) => Ok(value),
                    other => Err(ShownMismatch(other)),
                }
            }
        }
    )*};
}

shown_kind!(
    Volume(Volume),
    Flag(bool),
    Tone(Tone),
    Level(Level),
    PlayMode(PlayMode),
);

#[derive(Clone, Debug, Default)]
pub struct Overlay {
    entries: BTreeMap<ControlKey, Entry>,
    /// The `now` of the last [`Overlay::expire`]. Entries whose quiet window had already ended
    /// then are held only by `busy`, so their deadline is not offered again: without this a
    /// caller re-arming a timer for [`Overlay::next_deadline`] would spin on a past instant.
    expired_at: Option<Instant>,
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    value: Shown,
    quiet_until: Instant,
}

impl Overlay {
    pub const QUIET: Duration = Duration::from_millis(500);

    /// Show `value` for `key` from now until the quiet window after this change ends.
    pub fn set(&mut self, key: ControlKey, value: impl Into<Shown>, now: Instant) {
        self.entries.insert(
            key,
            Entry {
                value: value.into(),
                quiet_until: now + Self::QUIET,
            },
        );
    }

    /// What to draw: the user's value while the control is busy or quiet, else the device's.
    ///
    /// `T` is the control's type (`Volume`, `bool`, `Tone`, `Level`, `PlayMode`) or [`Shown`]
    /// itself; a held value of another kind, which no caller sets, yields `confirmed`.
    #[must_use]
    pub fn shown<T>(
        &self,
        key: &ControlKey,
        confirmed: T,
        busy: &BTreeSet<ControlKey>,
        now: Instant,
    ) -> T
    where
        T: Into<Shown> + TryFrom<Shown>,
    {
        match self.entries.get(key) {
            Some(entry) if busy.contains(key) || now < entry.quiet_until => {
                T::try_from(entry.value).unwrap_or(confirmed)
            }
            _ => confirmed,
        }
    }

    /// The user's value for `key`, if one is held, whatever the quiet window says.
    #[must_use]
    pub fn get(&self, key: &ControlKey) -> Option<Shown> {
        self.entries.get(key).map(|entry| entry.value)
    }

    pub fn clear(&mut self, key: &ControlKey) {
        self.entries.remove(key);
    }

    /// Drops entries that are past quiet and not busy.
    pub fn expire(&mut self, busy: &BTreeSet<ControlKey>, now: Instant) {
        self.entries
            .retain(|key, entry| busy.contains(key) || now < entry.quiet_until);
        self.expired_at = Some(now);
    }

    /// When the next quiet window ends, if one is still running as of the last
    /// [`Overlay::expire`]; an entry held only by `busy` waits for the next `expire`.
    #[must_use]
    pub fn next_deadline(&self) -> Option<Instant> {
        self.entries
            .values()
            .map(|entry| entry.quiet_until)
            .filter(|until| self.expired_at.is_none_or(|at| *until > at))
            .min()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use proptest::prelude::*;
    use rstest::rstest;

    use super::*;
    use crate::model::{PlayerId, RoomId};

    fn key() -> ControlKey {
        ControlKey::Volume(RoomId::new(
            PlayerId::new("RINCON_02AABBCC311101400").unwrap(),
        ))
    }

    fn volume(v: u8) -> Shown {
        Shown::Volume(Volume::new(v).unwrap())
    }

    #[rstest]
    #[case::quiet_and_idle(100, false, 41)]
    #[case::past_quiet_and_idle(500, false, 30)]
    #[case::past_quiet_but_busy(900, true, 41)]
    fn shows_the_users_value_while_busy_or_quiet(
        #[case] after_ms: u64,
        #[case] busy: bool,
        #[case] expected: u8,
    ) {
        let start = Instant::now();
        let mut overlay = Overlay::default();
        overlay.set(key(), volume(41), start);
        let busy = if busy {
            BTreeSet::from([key()])
        } else {
            BTreeSet::new()
        };
        let now = start + Duration::from_millis(after_ms);
        assert_eq!(
            overlay.shown(&key(), volume(30), &busy, now),
            volume(expected)
        );
    }

    /// Typed reads need no projection match at the caller, and a value held under the wrong
    /// kind falls back to the device's instead of being drawn as something else.
    #[rstest]
    #[case::same_kind(Shown::Flag(true), true)]
    #[case::other_kind(volume(41), false)]
    fn typed_reads_return_the_controls_own_type(#[case] held: Shown, #[case] shown: bool) {
        let start = Instant::now();
        let mut overlay = Overlay::default();
        overlay.set(key(), held, start);
        assert_eq!(overlay.shown(&key(), false, &BTreeSet::new(), start), shown);
        assert_eq!(
            overlay.shown(&key(), held, &BTreeSet::new(), start),
            held,
            "Shown itself still reads back as stored"
        );
    }

    #[test]
    fn a_busy_entry_past_quiet_offers_no_deadline_after_expire() {
        let start = Instant::now();
        let mut overlay = Overlay::default();
        overlay.set(key(), volume(41), start);
        assert_eq!(overlay.next_deadline(), Some(start + Overlay::QUIET));
        let busy = BTreeSet::from([key()]);
        overlay.expire(&busy, start + Duration::from_secs(1));
        assert_eq!(overlay.get(&key()), Some(volume(41)), "busy holds it");
        assert_eq!(overlay.next_deadline(), None);
        overlay.expire(&BTreeSet::new(), start + Duration::from_secs(2));
        assert_eq!(overlay.get(&key()), None);
    }

    #[derive(Clone, Debug)]
    enum Op {
        Set(u8),
        Clear,
        Busy(bool),
        Wait(u16),
        Expire,
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            (0..=100_u8).prop_map(Op::Set),
            Just(Op::Clear),
            any::<bool>().prop_map(Op::Busy),
            (0..1_000_u16).prop_map(Op::Wait),
            Just(Op::Expire),
        ]
    }

    proptest! {
        /// Against a model of the rule: the user's value is drawn exactly while it is held and the
        /// control is busy or within 500 ms of the last change; `clear` drops it at once.
        #[test]
        fn shown_follows_busy_quiet_and_clear(ops in proptest::collection::vec(op(), 1..60)) {
            let confirmed = volume(7);
            let start = Instant::now();
            let mut now = start;
            let mut overlay = Overlay::default();
            let mut busy = BTreeSet::new();
            let mut held: Option<(u8, Instant)> = None;
            for op in ops {
                match op {
                    Op::Set(v) => {
                        overlay.set(key(), volume(v), now);
                        held = Some((v, now));
                    }
                    Op::Clear => {
                        overlay.clear(&key());
                        held = None;
                    }
                    Op::Busy(on) => {
                        if on { busy.insert(key()); } else { busy.remove(&key()); }
                    }
                    Op::Wait(ms) => now += Duration::from_millis(u64::from(ms)),
                    Op::Expire => {
                        overlay.expire(&busy, now);
                        let quiet = held.is_some_and(|(_, at)| now < at + Overlay::QUIET);
                        if !busy.contains(&key()) && !quiet {
                            held = None;
                        }
                    }
                }
                let expected = match held {
                    Some((v, at)) if busy.contains(&key()) || now < at + Overlay::QUIET => volume(v),
                    _ => confirmed,
                };
                prop_assert_eq!(overlay.shown(&key(), confirmed, &busy, now), expected);
                if let Some(deadline) = overlay.next_deadline() {
                    prop_assert!(held.is_some(), "a deadline {deadline:?} with nothing held");
                }
            }
        }
    }
}

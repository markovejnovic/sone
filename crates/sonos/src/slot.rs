//! Write coalescing for one control of one player.
//!
//! A slot holds at most one pending write and at most one request in flight. Pushes merge into the
//! pending write ([`Coalesce`]: the latest value wins, steps add up, a set replaces queued steps),
//! and a send needs both the previous request answered and [`FLOOR`] since the previous send. So
//! a drag costs at most one request per 50 ms, nothing waits on a timer once the gesture stops,
//! and the final value always goes out.
//!
//! Laws, checked by the property test below: at most one request in flight; sends at least
//! [`FLOOR`] apart; the last value pushed is the last value sent; pushes spanning `d` cost at most
//! `1 + ceil(d / FLOOR)` sends.

use std::time::{Duration, Instant};

use crate::command::Change;
use crate::model::Volume;

/// The shortest gap between two sends from one slot (at most 20 a second).
pub const FLOOR: Duration = Duration::from_millis(50);

/// How a later write folds into a pending one.
pub trait Coalesce: Sized {
    #[must_use]
    fn coalesce(self, later: Self) -> Self;
}

impl Coalesce for Change<Volume> {
    fn coalesce(self, later: Self) -> Self {
        match (self, later) {
            (_, Self::Set(volume)) => Self::Set(volume),
            (Self::Set(volume), Self::Step(by)) => Self::Set(volume.saturating_step(by)),
            (Self::Step(a), Self::Step(b)) => Self::Step(a.saturating_add(b)),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Ready<W> {
    /// Send this now; the slot is in flight until [`Slot::complete`].
    Send(W),
    /// A write is pending but the floor holds it until then.
    Wait(Instant),
    /// Nothing to send, or a request is in flight and its completion will wake the slot.
    Idle,
}

#[derive(Debug)]
pub struct Slot<W> {
    pending: Option<W>,
    in_flight: bool,
    last_sent: Option<Instant>,
}

impl<W> Default for Slot<W> {
    fn default() -> Self {
        Self {
            pending: None,
            in_flight: false,
            last_sent: None,
        }
    }
}

impl<W: Coalesce> Slot<W> {
    pub fn push(&mut self, write: W) {
        self.pending = Some(match self.pending.take() {
            Some(pending) => pending.coalesce(write),
            None => write,
        });
    }

    pub fn ready(&mut self, now: Instant) -> Ready<W> {
        if self.in_flight || self.pending.is_none() {
            return Ready::Idle;
        }
        if let Some(at) = self.last_sent.map(|sent| sent + FLOOR)
            && now < at
        {
            return Ready::Wait(at);
        }
        let Some(write) = self.pending.take() else {
            return Ready::Idle;
        };
        self.in_flight = true;
        self.last_sent = Some(now);
        Ready::Send(write)
    }

    pub const fn complete(&mut self) {
        self.in_flight = false;
    }

    /// A write is pending or in flight.
    pub const fn is_busy(&self) -> bool {
        self.in_flight || self.pending.is_some()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use proptest::prelude::*;
    use rstest::rstest;

    use super::*;

    fn set(v: u8) -> Change<Volume> {
        Change::Set(Volume::new(v).unwrap())
    }

    #[rstest]
    #[case::set_replaces_steps(vec![Change::Step(3), Change::Step(2), set(40)], set(40))]
    #[case::steps_add_to_a_set(vec![set(40), Change::Step(3), Change::Step(-1)], set(42))]
    #[case::steps_sum(vec![Change::Step(3), Change::Step(4)], Change::Step(7))]
    #[case::steps_stop_at_the_top(vec![set(99), Change::Step(5)], set(100))]
    #[case::latest_set_wins(vec![set(10), set(90), set(41)], set(41))]
    fn pushes_coalesce(#[case] pushes: Vec<Change<Volume>>, #[case] sent: Change<Volume>) {
        let mut slot = Slot::default();
        for write in pushes {
            slot.push(write);
        }
        assert_eq!(slot.ready(Instant::now()), Ready::Send(sent));
    }

    #[test]
    fn the_floor_holds_a_second_send() {
        let start = Instant::now();
        let mut slot = Slot::default();
        slot.push(set(1));
        assert_eq!(slot.ready(start), Ready::Send(set(1)));
        slot.push(set(2));
        assert_eq!(slot.ready(start), Ready::Idle);
        slot.complete();
        assert_eq!(
            slot.ready(start + Duration::from_millis(10)),
            Ready::Wait(start + FLOOR)
        );
        assert_eq!(slot.ready(start + FLOOR), Ready::Send(set(2)));
    }

    /// A burst of pushes `(at_ms, value)` against a player answering each request after `rtt_ms`.
    /// Returns every send as `(at_ms, value)`. At one instant pushes land first, then completions,
    /// then the slot is asked for a send, as the actor drains its channel before pumping slots.
    fn simulate(pushes: &[(u64, u8)], rtt_ms: &[u64]) -> Vec<(u64, u8)> {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut by_time: BTreeMap<u64, Vec<u8>> = BTreeMap::new();
        for (ms, value) in pushes {
            by_time.entry(*ms).or_default().push(*value);
        }
        let mut slot = Slot::default();
        let mut sends = Vec::new();
        let mut completion: Option<u64> = None;
        let mut wake: Option<u64>;
        let mut now = 0;
        loop {
            if let Some(values) = by_time.remove(&now) {
                for value in values {
                    slot.push(set(value));
                }
            }
            if completion == Some(now) {
                slot.complete();
                completion = None;
            }
            match slot.ready(at(now)) {
                Ready::Send(Change::Set(volume)) => {
                    assert!(
                        completion.is_none(),
                        "sent at {now} ms with a request in flight"
                    );
                    sends.push((now, volume.get()));
                    let rtt = rtt_ms
                        .get(sends.len() % rtt_ms.len().max(1))
                        .copied()
                        .unwrap_or(0);
                    completion = Some(now + rtt);
                    wake = None;
                }
                Ready::Send(Change::Step(_)) => unreachable!("only sets are pushed"),
                Ready::Wait(deadline) => {
                    wake = Some(u64::try_from((deadline - start).as_millis()).unwrap());
                }
                Ready::Idle => wake = None,
            }
            let next = [by_time.keys().next().copied(), completion, wake]
                .into_iter()
                .flatten()
                .min();
            let Some(next) = next else { break };
            assert!(next >= now, "time went backwards: {next} < {now}");
            now = next;
        }
        sends
    }

    fn burst() -> impl Strategy<Value = (Vec<(u64, u8)>, Vec<u64>)> {
        let gaps = proptest::collection::vec((0..40_u64, 0..=100_u8), 1..120);
        let rtts = proptest::collection::vec(0..120_u64, 1..8);
        (gaps, rtts).prop_map(|(gaps, rtts)| {
            let mut t = 0;
            let pushes = gaps
                .into_iter()
                .map(|(gap, value)| {
                    t += gap;
                    (t, value)
                })
                .collect();
            (pushes, rtts)
        })
    }

    proptest! {
        #[test]
        fn sends_are_floored_bounded_and_end_on_the_last_value((pushes, rtts) in burst()) {
            let sends = simulate(&pushes, &rtts);
            let floor = u64::try_from(FLOOR.as_millis()).unwrap();
            for pair in sends.windows(2) {
                prop_assert!(pair[1].0 - pair[0].0 >= floor, "sends {pair:?} are closer than the floor");
            }
            let last_pushed = pushes.last().map(|(_, value)| *value);
            prop_assert_eq!(sends.last().map(|(_, value)| *value), last_pushed);
            let span = pushes.last().map_or(0, |(at, _)| *at) - pushes.first().map_or(0, |(at, _)| *at);
            let bound = 1 + span.div_ceil(floor);
            prop_assert!(
                u64::try_from(sends.len()).unwrap() <= bound,
                "{} pushes over {span} ms cost {} sends, bound {bound}",
                pushes.len(),
                sends.len()
            );
        }
    }
}

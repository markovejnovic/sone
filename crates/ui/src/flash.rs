//! The fault flash (design.md section 10): a control whose write failed blinks twice in vermilion,
//! 160 ms on and 160 ms off; each edge is one re-render. A key's icon and a fader's cap blink.

use std::time::{Duration, Instant};

use gpui::{App, ElementId, Window};

use crate::motion::{self, child_id};

/// One phase of the fault flash: on, off, on, off.
const FLASH_PHASE: Duration = Duration::from_millis(160);
const FLASH_PHASES: u32 = 4;

/// Whether a fault flash that began at `since` is lit now, waking the view at its next edge.
pub fn flash_lit(since: Instant, id: &ElementId, window: &mut Window, cx: &mut App) -> bool {
    if cx.reduce_motion() {
        return false;
    }
    let now = motion::now(cx);
    let (on, edge) = flash(now.saturating_duration_since(since));
    if let Some(after) = edge {
        motion::wake_at(child_id(id, "flash-wake"), now + after, window, cx);
    }
    on
}

/// Whether the fault flash is lit `elapsed` after the failure, and when it next changes.
fn flash(elapsed: Duration) -> (bool, Option<Duration>) {
    let phase = elapsed.as_millis() / FLASH_PHASE.as_millis();
    let Ok(phase) = u32::try_from(phase) else {
        return (false, None);
    };
    if phase >= FLASH_PHASES {
        return (false, None);
    }
    let into = elapsed.saturating_sub(FLASH_PHASE * phase);
    (
        phase.is_multiple_of(2),
        Some(FLASH_PHASE.saturating_sub(into)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[rstest]
    #[case::first_on(0, (true, Some(160)))]
    #[case::first_off(170, (false, Some(150)))]
    #[case::second_on(320, (true, Some(160)))]
    #[case::second_off(500, (false, Some(140)))]
    #[case::done(640, (false, None))]
    fn fault_flashes_twice(#[case] elapsed: u64, #[case] (on, edge): (bool, Option<u64>)) {
        assert_eq!(flash(ms(elapsed)), (on, edge.map(ms)));
    }
}

//! A local household for trying the remote without speakers.
//! No Household handle, network writes or saved room selection.
use std::time::Instant;

use jiff::tz::TimeZone;
use sone_kit::vm::{Intent, Vm};
use sone_sonos::{
    Actions, Command, HouseholdState, Overlay, Source, Track, Transport, TransportOp,
    TransportState,
};

use crate::{
    dispatch::{Desk, dispatch},
    present::{Now, present},
    scenes::{self, LIVING_ROOM, SKIP},
    ui_state::UiState,
};

const TRACKS: [&str; 3] = ["Harbour Lights", "Low Tide", "Sunday Drive"];

pub struct Demo {
    state: HouseholdState,
    ui: UiState,
    overlay: Overlay,
    // No speaker will confirm the optimistic controls. Keep the sample clock
    // fixed so the normal presenter retains edits until the demo is closed.
    now: Now,
}

impl Demo {
    pub fn new() -> Self {
        let now = Now {
            instant: Instant::now(),
            zone: TimeZone::system(),
        };
        let mut state = scenes::household();
        for group in &mut state.groups {
            if let Some(player) = &mut group.transport {
                player.actions = Actions::PLAY | Actions::PAUSE;
                if player.source != Source::LineIn {
                    player.source = Source::Queue;
                    player.actions |= SKIP;
                    player.track = Some(track(usize::from(!player.is_playing())));
                }
            }
        }
        Self {
            state,
            ui: scenes::ui(LIVING_ROOM, &now),
            overlay: Overlay::default(),
            now,
        }
    }

    pub fn vm(&self) -> Vm {
        present(&self.state, &self.overlay, &self.ui, &self.now)
    }

    pub fn input(&mut self, intent: Intent) {
        let commands = dispatch(
            intent,
            Desk {
                state: &self.state,
                overlay: &mut self.overlay,
                ui: &mut self.ui,
                now: &self.now,
            },
        );
        // Volume and EQ are already reflected in the local overlay.
        for command in commands {
            for group in &mut self.state.groups {
                let Some(player) = &mut group.transport else {
                    continue;
                };
                if let Command::Transport { room, op } = &command {
                    if *room == group.coordinator {
                        playback(player, *op);
                    }
                } else if command == Command::PauseAll {
                    player.state = TransportState::Paused;
                }
            }
        }
    }
}

fn track(index: usize) -> Track {
    Track {
        title: TRACKS[index].into(),
        artist: Some("The Quiet Hours".into()),
        album: None,
    }
}

fn playback(player: &mut Transport, op: TransportOp) {
    match op {
        TransportOp::PlayPause => {
            player.state = if player.is_playing() {
                TransportState::Paused
            } else {
                TransportState::Playing
            };
        }
        TransportOp::Previous | TransportOp::Next => {
            let Some(current) = &player.track else { return };
            let pos = TRACKS
                .iter()
                .position(|&name| name == current.title)
                .unwrap_or_default();
            let step = if op == TransportOp::Next {
                1
            } else {
                TRACKS.len() - 1
            };
            player.track = Some(track((pos + step) % TRACKS.len()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sone_kit::vm::{Center, Gesture, Page};
    use sone_sonos::{Level, Volume};

    #[test]
    fn transport_and_room_settings_are_local_to_the_demo() {
        let mut demo = Demo::new();
        let initial = demo.vm().current;
        demo.input(Intent::PlayPause);
        demo.input(Intent::Next);
        assert_ne!(
            demo.vm().current.as_ref().map(|c| &c.line),
            initial.as_ref().map(|c| &c.line)
        );
        assert_eq!(
            demo.vm().current.map(|c| c.transport.center),
            Some(Center::Play)
        );
        demo.input(Intent::Previous);
        demo.input(Intent::PlayPause);
        assert_eq!(demo.vm().current, initial);
        demo.input(Intent::Volume(Gesture::Set(Volume::clamped(17))));
        demo.input(Intent::ToggleMute);
        demo.input(Intent::RoomAt(0));
        demo.input(Intent::TogglePage(Page::Sound));
        demo.input(Intent::SubLevel(Gesture::Set(Level::clamped(4))));
        assert_eq!(demo.vm().page, Page::Sound);
        assert_eq!(
            demo.vm().current.and_then(|c| c.sound.sub).map(|s| s.level),
            Some(Level::clamped(4))
        );
        demo.input(Intent::RoomAt(2));
        assert!(
            demo.vm()
                .current
                .is_some_and(|c| c.muted && c.volume.value == Some(Volume::clamped(17)))
        );
        assert_eq!(Demo::new().vm().current, initial);
    }
}

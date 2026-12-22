//! A read-only dump of the live household: discover, snapshot, listen for 5 s, print, unsubscribe.
//!
//! `RUST_LOG=dial_sonos=debug cargo run -p dial-sonos --example read`; `DIAL_SEED=<ip>:1400` skips
//! mDNS. It runs with `Writes::DryRun` and sends no command at all, so it never writes to a speaker.

#![allow(clippy::print_stdout, reason = "the dump is the example's output")]

use std::net::SocketAddrV4;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use dial_sonos::{Config, Household, HouseholdState, Phase, Room, Update, Writes};

const LISTEN: Duration = Duration::from_secs(5);

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("dial_sonos=info"))
        .init();
    let seeds: Vec<SocketAddrV4> = match std::env::var("DIAL_SEED") {
        Ok(seed) => match seed.parse() {
            Ok(addr) => vec![addr],
            Err(err) => {
                println!("DIAL_SEED={seed:?} is not an address like 192.0.2.11:1400: {err}");
                return ExitCode::FAILURE;
            }
        },
        Err(_) => Vec::new(),
    };
    let config = Config {
        seeds,
        ..Config::new(Writes::DryRun)
    };
    let started = Instant::now();
    let (household, updates) = match Household::start(config) {
        Ok(started) => started,
        Err(err) => {
            println!("could not start the household: {err}");
            return ExitCode::FAILURE;
        }
    };

    let mut state = None;
    while let Ok(update) = updates.recv_timeout(Duration::from_secs(15)) {
        let Update::State(next) = update else {
            continue;
        };
        let settled = next.phase != Phase::Discovering;
        state = Some(next);
        if settled {
            break;
        }
    }
    let Some(mut state) = state.filter(|state| state.phase == Phase::Ready) else {
        println!("no household found");
        return ExitCode::FAILURE;
    };
    println!(
        "ready after {} ms; listening for {LISTEN:?}",
        started.elapsed().as_millis()
    );

    let listen_until = Instant::now() + LISTEN;
    while let Ok(update) = updates.recv_deadline(listen_until) {
        match update {
            Update::State(next) => {
                if next.events != state.events {
                    println!("events: {:?} -> {:?}", state.events, next.events);
                }
                state = next;
            }
            Update::Fault { control, fault, .. } => println!("fault: {control:?} {fault:?}"),
            Update::Notice(notice) => println!("notice: {notice:?}"),
        }
    }
    dump(&state);

    let stopping = Instant::now();
    drop(household);
    println!(
        "unsubscribed and stopped in {} ms",
        stopping.elapsed().as_millis()
    );
    ExitCode::SUCCESS
}

fn dump(state: &HouseholdState) {
    println!("\nevents: {:?}", state.events);
    println!("rooms (tray order):");
    for room in &state.rooms {
        print_room(room);
    }
    println!("groups:");
    for group in &state.groups {
        let name = |id| state.room(id).map_or("?", |room: &Room| room.name.as_str());
        let members: Vec<&str> = group.members.iter().map(name).collect();
        println!(
            "  {} led by {}: {members:?}, group volume {:?}, group mute {:?}",
            group.id.as_str(),
            name(&group.coordinator),
            group.volume.map(dial_sonos::Volume::get),
            group.mute
        );
        let Some(transport) = &group.transport else {
            println!("    transport unknown");
            continue;
        };
        println!(
            "    {:?} {:?}, track {:?}, actions {:?}",
            transport.state, transport.source, transport.track, transport.actions
        );
        println!(
            "    play mode {:?}, valid {:?}, crossfade {}, sleep {:?}",
            transport.play_mode, transport.valid, transport.crossfade, transport.sleep
        );
    }
}

fn print_room(room: &Room) {
    println!(
        "  {} ({}) [{}] {:?}",
        room.name,
        room.makeup.label(),
        room.id,
        room.reach
    );
    let Some(rendering) = &room.rendering else {
        println!("    not read yet");
        return;
    };
    println!(
        "    volume {} mute {} bass {} treble {} loudness {}",
        rendering.volume.get(),
        rendering.mute,
        rendering.bass.get(),
        rendering.treble.get(),
        rendering.loudness
    );
    let balance = rendering.balance.map(dial_sonos::Tone::get);
    println!(
        "    capabilities: home theatre {:?}, sub {:?}, balance {balance:?}",
        rendering.home_theatre, rendering.sub
    );
}

#!/usr/bin/env python3
"""Measures a dial binary against the budgets of docs/architecture.md section 10.

Every mode prints one JSON object on stdout; tools/budgets.sh reads them.

  measure.py --launch BINARY [--runs 8]     process start -> first frame (DIAL_TRACE=1,
                                            DIAL_QUIT_AFTER_MS=0), median of the runs
  measure.py --ready BINARY [--runs 3]      process start -> `household ready after N ms`
  measure.py --idle BINARY [--settle 10] [--seconds 60]
                                            one live read-only run: idle CPU, idle wakeups,
                                            footprint (idle and peak), threads, and every
                                            request the household logs while idle
  measure.py --metal-floor                  the peak footprint of one empty Metal pass
                                            (tools/metal-floor.swift), the part of any peak
                                            that is the driver's and not dial's

Every live result also records the screen: whether the display slept or the session was locked
(GPUI draws nothing then, so peak memory and visible-idle numbers would flatter dial), and the
window's last activity as dial logged it (key, visible, hidden).

Live modes run with DIAL_READ_ONLY=1, so the household reads and subscribes but never writes:
people are listening to these speakers.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import signal
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

READ_ONLY = {"DIAL_READ_ONLY": "1", "DIAL_TRACE": "1"}
FIRST_FRAME = re.compile(r"dial::root\] first frame after ([\d.]+) ms")
WINDOW = re.compile(r"dial::root\] window (Key|Visible|Hidden)$", re.MULTILINE)
METAL_FLOOR = re.compile(r"floor ([\d.]+) MB")
READY = re.compile(r"household ready after ([\d.]+) ms: (\d+) rooms")
EVENTS_LIVE = "events are live"
EVENTS_POLLING = re.compile(r"polling|Polling")
REQUEST = re.compile(r"dial_sonos::household::io\] (POST|GET|SUBSCRIBE|UNSUBSCRIBE|RENEW)\b")
FOOTPRINT = re.compile(r"(phys_footprint(?:_peak)?): ([\d.]+) (B|KB|MB|GB)")
UNITS = {"B": 1 / 1e6, "KB": 1e3 / 1e6, "MB": 1.0, "GB": 1e3}
# How long a live run may take to find the household before the idle window starts anyway.
FIND_WITHIN_S = 15.0


def env(extra: dict[str, str]) -> dict[str, str]:
    return {**os.environ, **extra}


def screen() -> dict[str, bool | None]:
    """Whether the main display sleeps and whether the session is locked; `None` if unknown."""
    asleep = subprocess.run(
        ["swift", "-"],
        input="import CoreGraphics; print(CGDisplayIsAsleep(CGMainDisplayID()) != 0)",
        capture_output=True,
        text=True,
        check=False,
    ).stdout.strip()
    users = subprocess.run(
        ["ioreg", "-n", "Root", "-d1", "-a"], capture_output=True, text=True, check=False
    ).stdout
    return {
        "display_asleep": {"true": True, "false": False}.get(asleep),
        "screen_locked": "CGSSessionScreenIsLocked" in users,
    }


def metal_floor() -> dict:
    """The peak footprint of tools/metal-floor.swift, in MB."""
    source = Path(__file__).with_name("metal-floor.swift")
    with tempfile.TemporaryDirectory(prefix="dial-metal-") as scratch:
        binary = Path(scratch) / "metal-floor"
        subprocess.run(["swiftc", "-O", str(source), "-o", str(binary)], check=True, capture_output=True)
        out = subprocess.run([str(binary)], capture_output=True, text=True, check=True).stdout
    found = METAL_FLOOR.search(out)
    if found is None:
        sys.exit(f"measure.py: metal-floor printed no floor: {out!r}")
    return {"metal_floor_mb": float(found.group(1)), **screen()}


def launch(binary: str, *, runs: int) -> dict:
    """Process start to the first frame, in ms, as dial logs it."""
    firsts, walls = [], []
    for _ in range(runs):
        started = time.perf_counter()
        done = subprocess.run(
            [binary],
            env=env({**READ_ONLY, "DIAL_QUIT_AFTER_MS": "0"}),
            capture_output=True,
            text=True,
            timeout=30,
            check=False,
        )
        walls.append((time.perf_counter() - started) * 1e3)
        found = FIRST_FRAME.search(done.stderr)
        if found is None:
            sys.exit(f"measure.py: no 'first frame after' line from {binary}:\n{done.stderr[-2000:]}")
        firsts.append(float(found.group(1)))
    return {
        "first_frame_ms": statistics.median(firsts),
        "first_frame_ms_all": firsts,
        "launch_to_exit_ms": statistics.median(walls),
        **screen(),
    }


def ready(binary: str, *, runs: int) -> dict:
    """Process start to the first `Phase::Ready`, in ms."""
    times, rooms = [], []
    for _ in range(runs):
        done = subprocess.run(
            [binary],
            env=env({**READ_ONLY, "DIAL_QUIT_AFTER_MS": "4000"}),
            capture_output=True,
            text=True,
            timeout=60,
            check=False,
        )
        found = READY.search(done.stderr)
        if found is None:
            sys.exit(f"measure.py: the household never got ready:\n{done.stderr[-2000:]}")
        times.append(float(found.group(1)))
        rooms.append(int(found.group(2)))
    return {"ready_ms": statistics.median(times), "ready_ms_all": times, "rooms": rooms[-1]}


def cpu_seconds(pid: int) -> float:
    """The process's CPU time, from `ps -o time` (`[[dd-]hh:]mm:ss.ss`)."""
    raw = subprocess.run(
        ["ps", "-o", "time=", "-p", str(pid)], capture_output=True, text=True, check=True
    ).stdout.strip()
    parts = raw.split(":")
    seconds = float(parts[-1])
    minutes = int(parts[-2]) if len(parts) > 1 else 0
    hours = int(parts[-3].split("-")[-1]) if len(parts) > 2 else 0
    return hours * 3600 + minutes * 60 + seconds


def footprint(pid: int) -> dict[str, float]:
    """`phys_footprint` and its peak, in MB."""
    text = subprocess.run(
        ["footprint", "-p", str(pid)], capture_output=True, text=True, check=False
    ).stdout
    return {name: float(value) * UNITS[unit] for name, value, unit in FOOTPRINT.findall(text)}


def threads(pid: int) -> int:
    out = subprocess.run(["ps", "-M", "-p", str(pid)], capture_output=True, text=True, check=True)
    return len(out.stdout.strip().splitlines()) - 1


def wakeups_per_second(pid: int, *, seconds: int) -> float:
    """Idle wakeups per second over `seconds`, from `top`'s running IDLEW total (`11+`)."""
    out = subprocess.run(
        ["top", "-l", str(seconds + 1), "-s", "1", "-pid", str(pid), "-stats", "pid,idlew"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    samples = [
        int(re.sub(r"\D", "", fields[1]))
        for fields in (line.split() for line in out.splitlines())
        if len(fields) > 1 and fields[0] == str(pid)
    ]
    if len(samples) < 2:
        return float("nan")
    return (samples[-1] - samples[0]) / (len(samples) - 1)


def idle(binary: str, *, settle: float, seconds: int) -> dict:
    """One live read-only run: settle, then watch it do nothing."""
    log = Path(tempfile.mkstemp(prefix="dial-idle-", suffix=".log")[1])
    with log.open("w") as sink:
        process = subprocess.Popen(
            [binary],
            env=env({**READ_ONLY, "RUST_LOG": "warn,dial=info,dial_sonos=debug"}),
            stdout=subprocess.DEVNULL,
            stderr=sink,
        )
    seen = screen()
    try:
        deadline = time.monotonic() + FIND_WITHIN_S
        while time.monotonic() < deadline and EVENTS_LIVE not in log.read_text():
            time.sleep(0.25)
        time.sleep(settle)
        text = log.read_text()
        events = "live" if EVENTS_LIVE in text else "polling" if EVENTS_POLLING.search(text) else "unknown"
        before = len(log.read_text().splitlines())
        cpu0, t0 = cpu_seconds(process.pid), time.monotonic()
        wakeups = wakeups_per_second(process.pid, seconds=min(seconds, 15))
        remaining = seconds - (time.monotonic() - t0)
        if remaining > 0:
            time.sleep(remaining)
        cpu1, t1 = cpu_seconds(process.pid), time.monotonic()
        memory = footprint(process.pid)
        thread_count = threads(process.pid)
        idle_lines = log.read_text().splitlines()[before:]
        windows = WINDOW.findall(log.read_text())
        after = screen()
    finally:
        process.send_signal(signal.SIGTERM)
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
    requests = [line for line in idle_lines if REQUEST.search(line)]
    return {
        "events": events,
        "idle_seconds": round(t1 - t0, 1),
        "idle_cpu_percent": (cpu1 - cpu0) / (t1 - t0) * 100,
        "idle_wakeups_per_s": wakeups,
        "footprint_mb": memory.get("phys_footprint", float("nan")),
        "footprint_peak_mb": memory.get("phys_footprint_peak", float("nan")),
        "threads": thread_count,
        "idle_requests": len(requests),
        "idle_request_lines": [line[-120:] for line in requests[:10]],
        "window": windows[-1].lower() if windows else "unknown",
        "display_asleep": None if None in (seen["display_asleep"], after["display_asleep"])
        else seen["display_asleep"] or after["display_asleep"],
        "screen_locked": seen["screen_locked"] or after["screen_locked"],
        "log": str(log),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--launch", metavar="BINARY")
    mode.add_argument("--ready", metavar="BINARY")
    mode.add_argument("--idle", metavar="BINARY")
    mode.add_argument("--metal-floor", action="store_true")
    parser.add_argument("--runs", type=int)
    parser.add_argument("--settle", type=float, default=10.0, help="seconds after events go live")
    parser.add_argument("--seconds", type=int, default=60, help="the idle window")
    args = parser.parse_args()
    if args.launch:
        result = launch(args.launch, runs=args.runs or 8)
    elif args.ready:
        result = ready(args.ready, runs=args.runs or 3)
    elif args.metal_floor:
        result = metal_floor()
    else:
        result = idle(args.idle, settle=args.settle, seconds=args.seconds)
    json.dump(result, sys.stdout)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()

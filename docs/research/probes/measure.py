"""Launch time, idle CPU and RSS of a GPUI binary. Usage: measure.py LABEL BINARY [RUNS]"""
import os, re, signal, subprocess, sys, time, statistics

label, binary = sys.argv[1], sys.argv[2]
runs = int(sys.argv[3]) if len(sys.argv) > 3 else 8

def ps(pid, fields):
    args = ["ps"]
    for f in fields.split(","):
        args += ["-o", f + "="]
    out = subprocess.run(args + ["-p", str(pid)], capture_output=True, text=True).stdout.split()
    return out

def cputime_s(t):  # [[dd-]hh:]mm:ss.ss
    parts = t.split(":")
    s = float(parts[-1]); m = int(parts[-2]) if len(parts) > 1 else 0
    h = int(parts[-3].split("-")[-1]) if len(parts) > 2 else 0
    return h * 3600 + m * 60 + s

# Launch: process start -> first frame drawn -> quit (PROBE_QUIT_AFTER_MS=0).
walls, firsts = [], []
for i in range(runs):
    env = dict(os.environ, PROBE_QUIT_AFTER_MS="0")
    t = time.perf_counter()
    p = subprocess.run([binary], env=env, capture_output=True, text=True, timeout=30)
    walls.append((time.perf_counter() - t) * 1000)
    m = re.search(r"first turn after open: ([\d.]+)(ms|µs|s) since main", p.stderr)
    if m:
        v = float(m.group(1)); unit = m.group(2)
        firsts.append(v * (1000 if unit == "s" else 0.001 if unit == "µs" else 1))
# Idle.
p = subprocess.Popen([binary], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
time.sleep(3)
rss0, cpu0 = ps(p.pid, "rss,time")
t0 = time.perf_counter()
samples = []
for _ in range(15):
    time.sleep(1)
    samples.append(int(ps(p.pid, "rss")[0]))
rss1, cpu1 = ps(p.pid, "rss,time")
elapsed = time.perf_counter() - t0
threads = subprocess.run(["ps", "-M", "-p", str(p.pid)], capture_output=True, text=True).stdout.count("\n") - 1
top = subprocess.run(["top", "-l", "1", "-pid", str(p.pid), "-stats", "pid,cpu,idlew,power,mem"], capture_output=True, text=True).stdout.strip().splitlines()[-1]
p.send_signal(signal.SIGTERM); p.wait(timeout=5)
cpu_pct = (cputime_s(cpu1) - cputime_s(cpu0)) / elapsed * 100
size = os.path.getsize(binary)
print(f"{label:<14} size {size/1e6:5.1f} MB | launch->first frame->exit median {statistics.median(walls):6.1f} ms (min {min(walls):.1f}) | in-process first frame median {statistics.median(firsts) if firsts else float('nan'):5.1f} ms | idle RSS {int(rss1)/1024:5.1f} MB (max {max(samples)/1024:.1f}) | idle CPU over {elapsed:.0f}s {cpu_pct:.3f}% (cputime {cpu0}->{cpu1}) | threads {threads} | top: {top}")

from datetime import datetime, timezone
from pathlib import Path
import hashlib
import itertools
import os
import shlex
import statistics
import subprocess
import sys

binary_root = Path(sys.argv[1])
candidate_description = sys.argv[2] if len(sys.argv) > 2 else "b445c073b"
binaries = {name: binary_root / f"2984-try-bench-{name}" for name in ("baseline", "candidate")}
configurations = tuple(itertools.product(("ordinary", "inline"), ("tcl8.6", "tcl9.0", "tcl9.1")))
runs = {config: [] for config in configurations}
print(f"Start {datetime.now(timezone.utc).isoformat()} loadavg={os.getloadavg()}", flush=True)
print("Workload includes 15 uncached compiles of 30 repeated commands. Concurrent gates share this host.")
cpu_limit = Path("/sys/fs/cgroup/cpu.max")
if cpu_limit.exists():
    print(f"CPU quota: {cpu_limit.read_text().strip()}")
for name, path in binaries.items():
    revision = "a9218d5c3" if name == "baseline" else candidate_description
    with path.open("rb") as binary:
        digest = hashlib.file_digest(binary, "sha256").hexdigest()
    print(f"{name} {revision} SHA256={digest} {path}")
for config_index, (mode, release) in enumerate(configurations):
    for pair in range(3):
        values = {}
        order = tuple(binaries)
        if (pair + config_index) % 2:
            order = tuple(reversed(order))
        print(f"Pair {pair + 1} {mode} {release} {','.join(order)} loadavg={os.getloadavg()}", flush=True)
        for name in order:
            argv = (str(binaries[name]), mode, release)
            print(f"$ {shlex.join(argv)}", flush=True)
            result = subprocess.run(argv, capture_output=True, text=True, check=False)
            print(result.stdout, end="")
            if result.stderr:
                print(f"stderr: {result.stderr}", end="")
            print(f"exit={result.returncode} stderr_bytes={len(result.stderr.encode())}", flush=True)
            assert result.returncode == 0 and not result.stderr
            fields = result.stdout.split()
            assert fields[:2] == [release, mode], fields
            metrics = dict(field.split("=", 1) for field in fields[2:])
            assert metrics["commands"] == "30" and metrics["compiles"] == "15", metrics
            assert metrics["guarded"] == ("30" if mode == "ordinary" else "0"), metrics
            assert metrics["beginCatch"] == ("90" if mode == "inline" else "0"), metrics
            values[name] = float(metrics["wall_ms"])
        runs[(mode, release)].append(values)
print(f"End {datetime.now(timezone.utc).isoformat()} loadavg={os.getloadavg()}")
print()
print("mode release | baseline median [min,max] ms | candidate median [min,max] ms | paired median change, min..max")
for (mode, release), pairs in runs.items():
    baseline = [pair["baseline"] for pair in pairs]
    candidate = [pair["candidate"] for pair in pairs]
    delta = [100 * ((pair["candidate"] / pair["baseline"]) - 1) for pair in pairs]
    print(
        f"{mode} {release} | "
        f"{statistics.median(baseline):.3f} [{min(baseline):.3f},{max(baseline):.3f}] | "
        f"{statistics.median(candidate):.3f} [{min(candidate):.3f},{max(candidate):.3f}] | "
        f"{statistics.median(delta):+.2f}% {min(delta):+.2f}..{max(delta):+.2f}%"
    )

#!/usr/bin/env python3
"""Independent validation of #3026 / PR #3068 (array search members and array statistics).

Runs every fixture in fx/ through each C Tcl reference and through both Rust runtimes
(TclVM and the standalone run_script) at the matching --tcl-version profile, via file
and stdin entry points, with a hard timeout per process. Standard library only.

usage: run.py [--rc /home/user/rc] [--extra DIR_WITH_core-8-6-16,core-9-0-4,core-9-1-b0]
"""
import argparse, concurrent.futures, datetime, hashlib, json, os, subprocess, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
p = argparse.ArgumentParser()
p.add_argument("--rc", type=Path, default=Path("/home/user/rc"))
p.add_argument("--bin", type=Path, default=Path.home() / ".local/bin")
p.add_argument("--extra", type=Path,
               default=Path("/tmp/claude-0/s/252694261972/scratchpad/v11/extra"))
p.add_argument("--timeout", type=float, default=20.0)
p.add_argument("--out", type=Path, default=HERE / "results.json")
a = p.parse_args()

refs = [(pl, prof, a.bin / f"tclsh{prof}", {}) for pl, prof in
        [("8.4.20", "8.4"), ("8.5.19", "8.5"), ("8.6.18", "8.6"), ("9.0.5", "9.0"), ("9.1.0", "9.1")]]
for pl, prof, tag in [("8.6.16", "8.6", "core-8-6-16"), ("9.0.4", "9.0", "core-9-0-4"),
                      ("9.1b0", "9.1", "core-9-1-b0")]:
    tree = a.extra / tag
    if (tree / "unix/tclsh").exists():
        refs.append((pl, prof, tree / "unix/tclsh", {"TCL_LIBRARY": str(tree / "library")}))
engines = {
    "tclvm": [a.rc / "target/debug/tclvm"],
    "standalone": [a.rc / "target/debug/examples/run_script", "--quiet"],
}
fixtures = sorted((HERE / "fx").glob("*.tcl"))

def run(cmd, env, fx, mode):
    argv = [str(c) for c in cmd] + ([str(fx)] if mode == "file" else [])
    try:
        pr = subprocess.run(argv, input=fx.read_bytes() if mode == "stdin" else b"",
                            capture_output=True, timeout=a.timeout,
                            env={**os.environ, "LC_ALL": "C.UTF-8", **env})
        return {"stdout": pr.stdout.decode("utf-8", "replace"),
                "stderr": pr.stderr.decode("utf-8", "replace"), "status": pr.returncode}
    except subprocess.TimeoutExpired:
        return {"stdout": "", "stderr": "TIMEOUT", "status": "timeout"}

def job(j):
    (pl, prof, sh, env), fx, mode = j
    ref = run([sh], env, fx, mode)
    row = {"fixture": fx.name, "patchlevel": pl, "profile": prof, "entry": mode, "reference": ref}
    for name, cmd in engines.items():
        out = run(cmd[:1] + ["--tcl-version", prof] + cmd[1:], {}, fx, mode)
        row[name] = out
        row[name + "_match"] = out == ref
    return row

jobs = [(r, fx, m) for r in refs for fx in fixtures for m in ("file", "stdin")]
with concurrent.futures.ThreadPoolExecutor(max_workers=8) as ex:
    rows = list(ex.map(job, jobs))

def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()
binaries = {n: {"path": str(c[0]), "sha256": sha(c[0]),
                "mtime": datetime.datetime.fromtimestamp(os.stat(c[0]).st_mtime,
                                                         datetime.timezone.utc).isoformat()}
            for n, c in engines.items()}
summary = {"fixtures": len(fixtures), "references": [r[0] for r in refs], "rows": len(rows),
           "comparisons": 2 * len(rows),
           "matches": {n: sum(r[n + "_match"] for r in rows) for n in engines},
           "mismatched_fixtures": {n: sorted({r["fixture"] for r in rows if not r[n + "_match"]})
                                   for n in engines}}
a.out.write_text(json.dumps({"binaries": binaries, "summary": summary, "rows": rows}, indent=1) + "\n")
for r in rows:
    for n in engines:
        if not r[n + "_match"]:
            print("MISMATCH", n, r["patchlevel"], r["entry"], r["fixture"])
tot = sum(summary["matches"].values())
print(f"{tot}/{summary['comparisons']} comparisons match", json.dumps(summary["matches"]))
sys.exit(0 if tot == summary["comparisons"] else 1)

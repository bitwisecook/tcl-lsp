"""Compare the standalone runtime and manifest-pinned Tcl on archived #2933 controls."""
import argparse
import difflib
import json
import os
from pathlib import Path
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("worktree", type=Path)
parser.add_argument("tcl_bin", type=Path)
args = parser.parse_args()
here = Path(__file__).resolve().parent
runner = args.worktree / "target/debug/examples/run_script"
manifest = args.worktree / "rust/tcl-dialect/data/reference-toolchains.tsv"
env = dict(os.environ, LC_ALL="C.UTF-8")
env.pop("TCL_LIBRARY", None)

def run(command, stdin=None):
    process = subprocess.run(command, input=stdin, env=env, capture_output=True,
                             cwd=here, timeout=30, check=False)
    return {
        "status": process.returncode,
        "stdout": process.stdout.decode("utf-8"),
        "stderr": process.stderr.decode("utf-8"),
    }

records = []
for manifest_line in manifest.read_text().splitlines():
    if not manifest_line or manifest_line.startswith("#"):
        continue
    release, expected, _ = manifest_line.split("\t")
    shell = args.tcl_bin / f"tclsh{release}"
    result = run([shell], b"puts [info patchlevel]\n")
    actual = result["stdout"].strip()
    if (actual != expected or result["status"] or result["stderr"]):
        raise SystemExit(f"{shell}: expected {expected}, got {result}")
    for script in sorted(here.glob("classic-*.tcl")):
        for mode in ("file", "stdin"):
            suffix = [script] if mode == "file" else []
            stdin = script.read_bytes() if mode == "stdin" else None
            expected_output = run([shell, *suffix], stdin)
            runtime_output = run([runner, "--quiet", "--tcl-version", release, *suffix], stdin)
            matches = expected_output == runtime_output
            records.append({
                "release": actual,
                "mode": mode,
                "script": script.name,
                "matches": matches,
                "reference": expected_output,
                "standalone": runtime_output,
            })
            print(f"{actual:6} {mode:5} {script.name:27} {'match' if matches else 'diff'}")
            if not matches:
                for key in ("stdout", "stderr"):
                    print("".join(difflib.unified_diff(
                        expected_output[key].splitlines(keepends=True),
                        runtime_output[key].splitlines(keepends=True),
                        fromfile=f"reference {key}", tofile=f"standalone {key}",
                    )), end="")
                if expected_output["status"] != runtime_output["status"]:
                    print(f"exit: {expected_output['status']} -> {runtime_output['status']}")
(here / "replay.jsonl").write_text("".join(json.dumps(row) + "\n" for row in records))
print(f"{sum(row['matches'] for row in records)}/{len(records)} exact process matches")

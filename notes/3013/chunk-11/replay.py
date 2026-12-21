import argparse
import concurrent.futures
import json
import os
import subprocess
import sys
from pathlib import Path

parser = argparse.ArgumentParser(description="Replay runtime fixtures across eight pinned and archived Tcl releases.")
parser.add_argument("checkout", type=Path, help="product checkout with fresh debug binaries")
parser.add_argument("tcl_bin", type=Path, help="directory with the five manifest-pinned Tcl shells")
parser.add_argument("extra_tcl", type=Path, help="directory with the three archived C Tcl source builds")
parser.add_argument("output", type=Path, help="path for the JSON receipt")
parser.add_argument("--fixture", action="append", type=Path, help="replay this fixture instead of the #3013 control")
parser.add_argument("--engine", action="append", choices=("tclvm", "standalone"), help="select an engine to compare")
parser.add_argument("--profile", action="append", choices=("8.4", "8.5", "8.6", "9.0", "9.1"), help="select Tcl profiles to replay")
args = parser.parse_args()

checkout = args.checkout.resolve()
vectors = args.fixture or [checkout / "rust/tcl-vm/tests/data/tclsh_parity/linked_variable_cells.tcl"]
selected_engines = args.engine or ["tclvm", "standalone"]
native = [
    (patch, profile, args.tcl_bin.resolve() / f"tclsh{profile}", {})
    for patch, profile in [
        ("8.4.20", "8.4"), ("8.5.19", "8.5"), ("8.6.18", "8.6"),
        ("9.0.5", "9.0"), ("9.1.0", "9.1")
    ]
]
for patch, profile, tag in [
    ("8.6.16", "8.6", "core-8-6-16"),
    ("9.0.4", "9.0", "core-9-0-4"),
    ("9.1b0", "9.1", "core-9-1-b0"),
]:
    tree = args.extra_tcl.resolve() / tag
    native.append((patch, profile, tree / "unix/tclsh", {"TCL_LIBRARY": str(tree / "library")}))
if args.profile:
    native = [reference for reference in native if reference[1] in args.profile]

def run(command, environment, fixture, mode):
    args = [*command, fixture] if mode == "file" else command
    data = fixture.read_bytes() if mode == "stdin" else None
    proc = subprocess.run(
        args, input=data, capture_output=True, check=False, timeout=60,
        env={**os.environ, "LC_ALL": "C.UTF-8", **environment},
    )
    return {
        "stdout": proc.stdout.decode("utf-8"),
        "stderr": proc.stderr.decode("utf-8"),
        "status": proc.returncode,
    }

def replay(job):
    (patch, profile, shell, env), fixture, mode = job
    reference = run([shell], env, fixture.resolve(), mode)
    engines = {}
    for name, command in (
        ("tclvm", [checkout / "target/debug/tclvm", "--tcl-version", profile]),
        ("standalone", [checkout / "target/debug/examples/run_script", "--quiet", "--tcl-version", profile]),
    ):
        if name in selected_engines:
            engines[name] = run(command, {}, fixture.resolve(), mode)
    return {
        "fixture": fixture.name, "patchlevel": patch, "entry": mode,
        "reference": reference, **engines,
        "match": all(result == reference for result in engines.values()),
    }

jobs = [
    (ref, fixture, mode)
    for ref in native for fixture in vectors for mode in ("file", "stdin")
]
with concurrent.futures.ThreadPoolExecutor(max_workers=4) as executor:
    rows = list(executor.map(replay, jobs))
receipt = {
    "product": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=checkout, text=True).strip(),
    "comparisons": rows,
}
args.output.write_text(json.dumps(receipt, indent=2) + "\n")
differences = [row for row in rows if not row["match"]]
for row in differences:
    for engine in selected_engines:
        if row[engine] != row["reference"]:
            print(row["patchlevel"], row["entry"], row["fixture"], engine)
print(f"{len(rows) - len(differences)}/{len(rows)} reference rows match the selected runtimes")
sys.exit(bool(differences))

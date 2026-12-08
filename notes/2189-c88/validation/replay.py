import argparse
import json
import os
from pathlib import Path
import subprocess

parser = argparse.ArgumentParser()
parser.add_argument("fixture_dir", type=Path)
parser.add_argument("reference_dir", type=Path)
parser.add_argument("native", type=Path)
parser.add_argument("standalone", type=Path)
parser.add_argument("--expect-differences", action="store_true")
args = parser.parse_args()
environment = os.environ.copy()
environment.pop("TCL_LIBRARY", None)
mismatches = 0
for source in sorted(args.fixture_dir.glob("*.tcl")):
    for release in ("8.4", "8.5", "8.6", "9.0", "9.1"):
        commands = {
            "reference": [args.reference_dir / ("tclsh" + release), source],
            "native": [args.native, "--tcl-version", release, source],
            "standalone": [args.standalone, "--quiet", "--tcl-version", release, source],
        }
        actual = {}
        for name, argv in commands.items():
            result = subprocess.run(argv, env=environment, capture_output=True, timeout=60, check=False)
            actual[name] = {
                "command": list(map(str, argv)),
                "exit": result.returncode,
                "stdout": result.stdout.decode("utf-8"),
                "stderr": result.stderr.decode("utf-8"),
            }
        match = {}
        for name in ("native", "standalone"):
            match[name] = all(
                actual[name][key] == actual["reference"][key] for key in ("exit", "stdout", "stderr")
            )
        mismatches += sum(not ok for ok in match.values())
        print(json.dumps({"fixture": source.name, "release": release, "match": match, **actual}))
if args.expect_differences:
    raise SystemExit(0 if mismatches else 1)
raise SystemExit(1 if mismatches else 0)

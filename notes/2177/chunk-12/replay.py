"""Replay #2177 through both runtimes and compare CLI rewrites on all Tcl pins."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import NamedTemporaryFile


HERE = Path(__file__).resolve().parent
REFERENCE_CASES = HERE.parents[1] / "release-2.2.8" / "engine-reference" / "2177"
FIXTURE_PATH = Path("rust/tcl-vm/tests/data/tclsh_parity/character_command_offsets.tcl")
PINS = (
    ("8.4", "8.4.20", "tmp/tcl-bin/tclsh8.4"),
    ("8.5", "8.5.19", "tmp/tcl-bin/tclsh8.5"),
    ("8.6", "8.6.18", "tmp/tcl-bin/tclsh8.6"),
    ("9.0", "9.0.5", "tmp/tcl-bin/tclsh9.0"),
    ("9.1", "9.1.0", "tmp/tcl-bin/tclsh9.1"),
    ("9.0", "9.0.4", "tmp/2177-reference/historical-9.0/bin/tclsh9.0"),
    ("9.1", "9.1b0", "tmp/2177-reference/historical-9.1/bin/tclsh9.1"),
)
ENV = dict(os.environ, LANG="C.UTF-8", LC_ALL="C.UTF-8")
ENV.pop("TCL_LIBRARY", None)


def run(argv, source=None):
    process = subprocess.run(argv, input=source, capture_output=True, env=ENV, timeout=30)
    return {
        "status": process.returncode,
        "stdout": process.stdout.decode("utf-8", errors="backslashreplace"),
        "stderr": process.stderr.decode("utf-8", errors="backslashreplace"),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("worktree", type=Path)
    args = parser.parse_args()
    root = args.worktree.resolve()
    cases = sorted(REFERENCE_CASES.glob("*.tcl")) + [root / FIXTURE_PATH, HERE / "c63-captures.tcl"]
    target = Path(os.environ.get("CARGO_TARGET_DIR", root / "target")) / "debug"
    engines = {"tclvm": target / "tclvm", "standalone": target / "examples/run_script"}
    optimiser_fixture = HERE / "optimiser-offset.tcl"
    differences = 0
    for release, pin, shell in PINS:
        interpreter = root / shell
        check = run([interpreter], b"puts [info patchlevel]\n")
        if check != {"status": 0, "stdout": pin + "\n", "stderr": ""}:
            raise RuntimeError(f"{interpreter} did not report {pin}: {check}")
        for script in cases:
            expected = run([interpreter, script])
            for engine, binary in engines.items():
                actual = run([binary, "--tcl-version", release, script])
                match = actual == expected
                if script.name == "case.tcl" and release.startswith("9."):
                    # Each launcher adds its own source path and error trace.
                    message = 'invalid command name "case"'
                    match = (actual["status"] == expected["status"] == 1
                             and actual["stdout"] == expected["stdout"] == ""
                             and message in expected["stderr"] and message in actual["stderr"])
                differences += not match
                print(json.dumps({"pin": pin, "case": script.name, "engine": engine,
                                  "match": match, "expected": expected, "actual": actual},
                                 ensure_ascii=False))
        expected = run([interpreter, optimiser_fixture])
        for dialect in ("tcl", f"tcl{release}"):
            rewrite = run([target / "tcl", "opt", "--dialect", dialect, optimiser_fixture])
            with NamedTemporaryFile(mode="w", encoding="utf-8", suffix=".tcl") as script:
                script.write(rewrite["stdout"])
                script.flush()
                actual = run([interpreter, script.name])
            match = (rewrite["status"] == 0 and not rewrite["stderr"] and actual == expected
                     and "-start 2147483648" in rewrite["stdout"]
                     and "puts aXc" in rewrite["stdout"])
            differences += not match
            print(json.dumps({"pin": pin, "case": optimiser_fixture.name, "dialect": dialect,
                              "match": match, "expected": expected, "actual": actual,
                              "rewrite": rewrite}, ensure_ascii=False))
    return bool(differences)


if __name__ == "__main__":
    sys.exit(main())

import argparse
import concurrent.futures
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

parser = argparse.ArgumentParser(description="Compare scoped #3008 controls against eight C Tcl builds.")
parser.add_argument("checkout", type=Path)
parser.add_argument("tcl_bin", type=Path, help="directory with the five manifest-pinned shells")
parser.add_argument("extra_tcl", type=Path, help="directory with the three archived source builds")
parser.add_argument("output", type=Path)
args = parser.parse_args()

checkout = args.checkout.resolve()
notes = Path(__file__).resolve().parents[2]
references = [
    (patch, profile, args.tcl_bin.resolve() / f"tclsh{profile}", {})
    for patch, profile in [
        ("8.4.20", "8.4"), ("8.5.19", "8.5"), ("8.6.18", "8.6"),
        ("9.0.5", "9.0"), ("9.1.0", "9.1"),
    ]
]
for patch, profile, tag in [
    ("8.6.16", "8.6", "core-8-6-16"), ("9.0.4", "9.0", "core-9-0-4"),
    ("9.1b0", "9.1", "core-9-1-b0"),
]:
    tree = args.extra_tcl.resolve() / tag
    references.append((patch, profile, tree / "unix/tclsh", {"TCL_LIBRARY": str(tree / "library")}))

both = ("tclvm", "standalone")
plain = ("file", "stdin")
core = checkout / "rust/tcl-vm/tests/data/tclsh_parity"
cases = [
    ("C95", notes / "C95/probe.tcl", plain, "8.4", both),
    ("C95-stale", notes / "C95/stale-import/stale_import.tcl", plain, "8.4", both),
    ("C96/C171", core / "source_and_unknown_codes.tcl", plain, "8.4", both),
    ("C97", notes / "C97/main.tcl", plain, "8.4", both),
    ("C104", notes / "C104/script-value.tcl", plain, "8.6", ("standalone",)),
    ("C105", notes / "C105/plain.tcl", ("file", "source"), "8.5", ("standalone",)),
    ("C105/C108", notes / "C105/direct-combined.tcl", ("file",), "8.6", both),
    ("C106", notes / "C106/plain.tcl", ("file", "source"), "8.5", ("tclvm",)),
    ("C107", notes / "C107/physical.tcl", ("file", "source"), "8.6", ("standalone",)),
    ("C108", notes / "C108/representation-only.tcl", plain, "8.6", ("tclvm",)),
    ("C122", notes / "2273/c122-interp-lookup-errorcode.tcl", plain, "8.4", ("tclvm",)),
    ("C230", notes / "2938/repros/c163-word-location.tcl", (*plain, "source"), "8.4", ("standalone",)),
]


def run(command, environment, fixture, entry, directory):
    if entry == "file":
        command = [*command, fixture.name]
        data = None
    elif entry == "source":
        data = f"source {{{fixture.name}}}\n".encode()
    else:
        data = fixture.read_bytes()
    result = subprocess.run(
        command, input=data, cwd=directory, capture_output=True, check=False, timeout=60,
        env={**os.environ, "LC_ALL": "C.UTF-8", **environment},
    )
    return {
        "stdout": result.stdout.decode("utf-8", errors="backslashreplace").replace(directory, "<fixture-root>"),
        "stderr": result.stderr.decode("utf-8", errors="backslashreplace").replace(directory, "<fixture-root>"),
        "status": result.returncode,
    }


def replay(job):
    patch, profile, native, env, key, fixture, entry, engines = job
    commands = {
        "tclvm": [checkout / "target/debug/tclvm", "--tcl-version", profile],
        "standalone": [checkout / "target/debug/examples/run_script", "--quiet", "--tcl-version", profile],
    }
    with tempfile.TemporaryDirectory(prefix="tcl-lsp-3008-") as directory:
        shutil.copyfile(fixture, Path(directory) / fixture.name)
        if key == "C97":
            for dependency in ("child.tcl", "bad.tcl"):
                shutil.copyfile(fixture.parent / dependency, Path(directory) / dependency)
        reference = run([native], env, fixture, entry, directory)
        actual = {engine: run(commands[engine], {}, fixture, entry, directory) for engine in engines}
    return {
        "case": key, "fixture": fixture.name, "patchlevel": patch, "entry": entry,
        "reference": reference, "actual": actual,
        "matches": {engine: output == reference for engine, output in actual.items()},
    }


jobs = [
    (patch, profile, native, env, key, fixture, entry, engines)
    for patch, profile, native, env in references
    for key, fixture, entries, minimum, engines in cases
    if profile >= minimum
    for entry in entries
]
with concurrent.futures.ThreadPoolExecutor(max_workers=4) as executor:
    rows = list(executor.map(replay, jobs))
receipt = {
    "product": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=checkout, text=True).strip(),
    "comparisons": rows,
}
args.output.write_text(json.dumps(receipt, indent=2) + "\n")
passed = 0
total = 0
for row in rows:
    for engine, matches in row["matches"].items():
        total += 1
        passed += matches
        if not matches:
            print(row["patchlevel"], row["entry"], row["case"], engine)
print(f"{passed}/{total} comparisons match C Tcl")
sys.exit(passed != total)

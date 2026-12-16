"""Verify clean-merge receipts against the same eight pinned Tcl builds."""
import os
from pathlib import Path
import subprocess
import sys

native, receipt, query, rename = map(Path, sys.argv[1:])
pins = {
    "8.5.19": "current/bin/tclsh8.5",
    "8.6.16": "archive/src/tcl8.6.16/unix/tclsh",
    "8.6.18": "current/bin/tclsh8.6",
    "9.0.4": "archive/bin/tclsh9.0",
    "9.0.5": "current/bin/tclsh9.0",
    "9.1b0": "archive/bin/tclsh9.1",
    "9.1.0": "current/bin/tclsh9.1",
}
expected = b"user {supplied sample}\nbuiltin 1\nadded {supplied sample} size 1\nrestored 1\n"
env = dict(os.environ)
env.pop("TCL_LIBRARY", None)


def run(executable, program, *arguments):
    result = subprocess.run([executable, program, *arguments], capture_output=True, env=env)
    return result.returncode, result.stdout, result.stderr


source_check = receipt / "source-result.tcl"
source_check.write_text(
    "set code [catch {source [lindex $argv 0]} result]\n"
    "puts [list source-result $code $result]\n"
    "if {$code != 0} {exit 1}\n"
)


for patchlevel, executable in pins.items():
    exact = receipt / "native" / f"tcl{patchlevel}"
    assert exact.with_suffix(exact.suffix + ".status").read_text() == "0\n", patchlevel
    assert exact.with_suffix(exact.suffix + ".stdout").read_bytes() == expected, patchlevel
    assert exact.with_suffix(exact.suffix + ".stderr").read_bytes() == b"", patchlevel
    print(patchlevel, "exact", repr((0, expected, b"")), sep="\t")
    query_result = run(native / executable, query)
    assert query_result == (0, b"{A sample} {B sample}\n1 1\n", b""), patchlevel
    print(patchlevel, "map-query", repr(query_result), sep="\t")
    for case, rewritten in (("glob", "glob-worker-tcl8.6"), ("literal", "literal-job-tcl8.6")):
        original_result = run(native / executable, rename / case / "input.tcl")
        rewritten_result = run(native / executable, receipt / "rename" / f"{rewritten}.tcl")
        assert original_result == rewritten_result == (0, b"1\n", b""), (patchlevel, case)
        source_original = run(native / executable, source_check, rename / case / "input.tcl")
        source_rewritten = run(
            native / executable, source_check, receipt / "rename" / f"{rewritten}.tcl"
        )
        assert source_original == source_rewritten == (0, b"1\nsource-result 0 {}\n", b""), (patchlevel, case)
        print(patchlevel, case, repr(rewritten_result), "source result {}", sep="\t")

native_84 = receipt / "native" / "tcl8.4.20"
assert native_84.with_suffix(".20.status").read_text() == "1\n"
assert native_84.with_suffix(".20.stdout").read_bytes() == b""
assert b'bad option "ensemble"' in native_84.with_suffix(".20.stderr").read_bytes()
print("8.4.20", "exact", "exit 1 for unavailable ensemble; empty stdout", sep="\t")

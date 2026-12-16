"""Verify C6 through fresh LSP rename and run the emitted edits in Tcl."""
import json
import os
from pathlib import Path
import subprocess
import sys

inputs = Path(sys.argv[1])
receipt = Path(sys.argv[2])
receipt.mkdir(parents=True, exist_ok=True)
root = Path(os.environ["CARGO_TARGET_DIR"])
server = root / "debug/tcl-lsp-server"
probe = Path(".claude/skills/tcl-probe/tcl_probe.py")
pins = Path(os.environ["TCL_LSP_TCL_BIN_DIR"])
env = os.environ.copy()
env.pop("TCL_LIBRARY", None)


def rename(case, new_name, profile):
    src = inputs / case / "input.tcl"
    run = subprocess.run(
        [
            sys.executable, probe, "lsp", "rename", src, "--at", "proc work",
            "--offset", "5", "--new-name", new_name,
            "--server-bin", server, "--language-id", profile, "--require-fresh", "--json",
        ],
        capture_output=True,
        text=True,
        check=True,
    )
    (receipt / f"{case}-{new_name}-{profile}.json").write_text(run.stdout)
    result = json.loads(run.stdout)["result"]
    return src, result


def apply(source, edits):
    lines = source.splitlines(keepends=True)
    for edit in reversed(edits):
        line, col = edit["line0"], edit["col0"]
        assert edit["end_line0"] == line
        assert edit["text"] == lines[line][col:edit["end_col0"]]
        lines[line] = lines[line][:col] + edit["new_text"] + lines[line][edit["end_col0"]:]
    return "".join(lines)


def native(program, release):
    run = subprocess.run([pins / f"tclsh{release}", program], env=env, capture_output=True)
    return run.returncode, run.stdout, run.stderr


for release in ["8.5", "8.6", "9.0", "9.1"]:
    profile = f"tcl{release}"
    _, refusal = rename("glob", "job", profile)
    assert refusal["count"] == 0 and "wo*" in refusal["error"] and "job" in refusal["error"], refusal
    for case, new_name, expected_count in [("glob", "worker", 2), ("literal", "job", 3)]:
        src, result = rename(case, new_name, profile)
        assert result["count"] == expected_count and result["status"] == "OK", result
        output = receipt / f"{case}-{new_name}-{profile}.tcl"
        output.write_text(apply(src.read_text(), result["locations"]))
        original, rewritten = native(src, release), native(output, release)
        assert original == rewritten == (0, b"1\n", b""), (original, rewritten)
        print(f"{profile} {case} {new_name}: {result['count']} edits; {rewritten!r}")

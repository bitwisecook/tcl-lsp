"""Check the Tcl release split for deletion while a namespace is active."""
from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile

root = Path(__file__).parent
repo = Path(sys.argv[1]).resolve()
pins = Path(sys.argv[2]).resolve()
receipt = Path(sys.argv[3])
fixture = root / "delayed-teardown/delayed-teardown.tcl"
probe = repo / ".claude/skills/tcl-probe/tcl_probe.py"
env = dict(os.environ, TCL_PROBE_TCLSH_DIR=str(pins))
expected = {"tcl8.6": [7, 10], "tcl9.0": [10], "tcl9.1": [10]}

def run(*words):
    output = subprocess.run(
        [sys.executable, str(probe), *map(str, words), "--require-fresh", "--json"],
        cwd=repo, env=env, text=True, capture_output=True, timeout=180, check=True,
    )
    return json.loads(output.stdout)

cli = run("diag", fixture, "--show-suppressed", "--oracle",
          "--dialect", "tcl8.6", "--dialect", "tcl9.0", "--dialect", "tcl9.1",
          "--tcl-bin", repo / "target/debug/tcl")
lsp = {}
for profile, lines in expected.items():
    warnings = [
        row["line1"] for row in cli["diagnostics"]
        if row["dialect"] == profile and row["code"] == "W123" and not row["suppressed"]
    ]
    assert warnings == lines, (profile, warnings, lines)
    oracle = next(row for row in cli["oracle"] if row["dialect"] == profile)
    assert oracle["exit_code"] == 1 and oracle["first_line"] == 'invalid command name "obj"', oracle
    assert oracle["stdout"] == ("" if profile == "tcl8.6" else "hit\n"), oracle
    with tempfile.TemporaryDirectory(dir=root) as workspace:
        pinned = Path(workspace) / fixture.name
        pinned.write_text(f"# tcl-dialect: {profile}\n" + fixture.read_text())
        result = run("lsp", "diagnostics", pinned, "--settle", "--scan-timeout", 65,
                     "--server-bin", repo / "target/debug/tcl-lsp-server")
    assert result["result"]["publish"] == "settled", result
    warnings = [row["line1"] - 1 for row in result["result"]["diagnostics"] if row["code"] == "W123"]
    assert warnings == lines, (profile, warnings, lines)
    lsp[profile] = result
receipt.write_text(json.dumps({"cli": cli, "lsp": lsp}, indent=2) + "\n")
print("3/3 active-frame teardown profiles matched CLI, settled LSP and pinned Tcl")

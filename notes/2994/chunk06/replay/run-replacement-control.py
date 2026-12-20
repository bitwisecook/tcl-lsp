"""Replay class slot replacement through pinned Tcl, fresh CLI and settled LSP."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

root = Path(__file__).parent
repo = Path(sys.argv[1]).resolve()
pins = Path(sys.argv[2]).resolve()
receipt = Path(sys.argv[3])
fixture = root / "class-replacement/class-replacement.tcl"
probe = repo / ".claude/skills/tcl-probe/tcl_probe.py"
profiles = ("tcl8.6", "tcl9.0", "tcl9.1")
expected_lines = [17, 22, 25]
expected_stdout = (
    'hit\n1\ninvalid command name "original"\n'
    'moved\n1\ninvalid command name "relocated"\n'
    'alias\n1\ninvalid command name "aliased"\n'
)
env = dict(os.environ, TCL_PROBE_TCLSH_DIR=str(pins))


def run(*words):
    output = subprocess.run(
        [sys.executable, str(probe), *map(str, words), "--require-fresh", "--json"],
        cwd=repo, env=env, text=True, capture_output=True, timeout=180, check=True,
    )
    return json.loads(output.stdout)


flags = [part for profile in profiles for part in ("--dialect", profile)]
cli = run("diag", fixture, *flags, "--show-suppressed", "--oracle",
          "--tcl-bin", repo / "target/debug/tcl")
lsp = {}
for profile in profiles:
    warnings = [
        row["line1"] for row in cli["diagnostics"]
        if row["dialect"] == profile and row["code"] == "W123" and not row["suppressed"]
    ]
    assert warnings == expected_lines, (profile, warnings)
    oracle = next(row for row in cli["oracle"] if row["dialect"] == profile)
    assert oracle["exit_code"] == 0 and oracle["stdout"] == expected_stdout, oracle
    with tempfile.TemporaryDirectory(dir=root) as workspace:
        pinned = Path(workspace) / fixture.name
        pinned.write_text(f"# tcl-dialect: {profile}\n" + fixture.read_text())
        result = run("lsp", "diagnostics", pinned, "--settle", "--scan-timeout", 65,
                     "--server-bin", repo / "target/debug/tcl-lsp-server")
    assert result["result"]["publish"] == "settled", result
    warnings = [row["line1"] - 1 for row in result["result"]["diagnostics"] if row["code"] == "W123"]
    assert warnings == expected_lines, (profile, warnings)
    lsp[profile] = result
receipt.write_text(json.dumps({"cli": cli, "lsp": lsp}, indent=2) + "\n")
print("3/3 class replacement profiles matched CLI, settled LSP and pinned Tcl")

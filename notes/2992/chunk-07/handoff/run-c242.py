"""Replay the exact C242 witness against fresh product binaries."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("fixture", type=Path)
parser.add_argument("receipt", type=Path)
parser.add_argument("expected", choices=["red", "green"])
args = parser.parse_args()
args.receipt.mkdir(parents=True, exist_ok=True)
cli = Path(os.environ["CARGO_TARGET_DIR"]) / "debug/tcl"
server = cli.with_name("tcl-lsp-server")
probe = Path(".claude/skills/tcl-probe/tcl_probe.py")
profiles = ("tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1")
expected_positions = [(13, 34)]
if args.expected == "red":
    expected_positions.insert(0, (11, 24))


def capture(name, argv):
    completed = subprocess.run(
        [sys.executable, str(probe), *argv, "--require-fresh", "--json"],
        capture_output=True,
        text=True,
        check=False,
    )
    (args.receipt / f"{name}.json").write_text(completed.stdout)
    (args.receipt / f"{name}.stderr").write_text(completed.stderr)
    completed.check_returncode()
    return json.loads(completed.stdout)


def positions(rows):
    return [
        (row["line1"], row["col1"])
        for row in rows
        if row["code"] == "W001" and not row.get("suppressed", False)
    ]


diag = capture(
    "cli",
    ["diag", str(args.fixture), "--tcl-bin", str(cli), "--show-suppressed"]
    + [word for profile in profiles for word in ("--dialect", profile)],
)
for profile in profiles:
    cli_rows = [d for d in diag["diagnostics"] if d["dialect"] == profile]
    lsp = capture(
        f"lsp-{profile}",
        ["lsp", "diagnostics", str(args.fixture), "--server-bin", str(server),
         "--settle", "--language-id", profile],
    )["result"]
    cli_positions = positions(cli_rows)
    lsp_positions = positions(lsp["diagnostics"])
    print(f"{profile}: CLI {cli_positions} LSP {lsp_positions} at 1-based positions")
    assert cli_positions == lsp_positions == expected_positions, profile
    assert lsp["publish"] == "settled", profile

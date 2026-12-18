"""Replay C347 report and controls on a fresh CLI and settled language server."""
import json
import os
from pathlib import Path
import subprocess
import sys

fixtures, receipts = map(Path, sys.argv[1:])
receipts.mkdir(parents=True, exist_ok=True)
cli = Path(os.environ["CARGO_TARGET_DIR"]) / "debug/tcl"
server = cli.with_name("tcl-lsp-server")
probe = Path(".claude/skills/tcl-probe/tcl_probe.py")


def capture(label, *args):
    run = subprocess.run(
        [sys.executable, probe, *args, "--require-fresh", "--json"],
        capture_output=True,
        text=True,
    )
    (receipts / f"{label}.json").write_text(run.stdout)
    (receipts / f"{label}.stderr").write_text(run.stderr)
    run.check_returncode()
    return json.loads(run.stdout)


def positions(rows):
    return [
        (row["line1"], row["col1"])
        for row in rows
        if row["code"] == "W001" and not row.get("suppressed", False)
    ]


for profile in ("tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"):
    cases = {
        "idle-map": [(3, 12)],
        "timer-map": [(3, 12)],
        "fileevent-map": [(3, 12)],
        "time-zero-map": [(3, 12)],
        "foreach-subcommands": [(6, 12)],
        "time-positive-control": [],
    }
    if profile != "tcl8.5":
        cases["foreach-parameters"] = [(6, 12)]
    for case, expected in cases.items():
        fixture = fixtures / f"{case}.tcl"
        cli_rows = capture(
            f"{profile}-{case}-cli", "diag", fixture,
            "--tcl-bin", cli, "--dialect", profile, "--show-suppressed",
        )["diagnostics"]
        lsp = capture(
            f"{profile}-{case}-lsp", "lsp", "diagnostics", fixture,
            "--server-bin", server, "--language-id", profile, "--settle",
        )["result"]
        assert lsp["publish"] == "settled", (profile, case)
        observed = (positions(cli_rows), positions(lsp["diagnostics"]))
        assert observed == (expected, expected), (profile, case, observed)
        print(f"{profile}\t{case}\t{observed[0]}\t{observed[1]}")

"""Check the C242 release and query controls against fresh binaries."""
import json
import os
from pathlib import Path
import subprocess
import sys

fixtures, receipt = map(Path, sys.argv[1:])
receipt.mkdir(parents=True, exist_ok=True)
cli = Path(os.environ["CARGO_TARGET_DIR"]) / "debug/tcl"
server = cli.with_name("tcl-lsp-server")
probe = Path(".claude/skills/tcl-probe/tcl_probe.py")


def capture(label, *arguments):
    completed = subprocess.run(
        [sys.executable, probe, *arguments, "--require-fresh", "--json"],
        capture_output=True,
        text=True,
    )
    (receipt / f"{label}.json").write_text(completed.stdout)
    (receipt / f"{label}.stderr").write_text(completed.stderr)
    completed.check_returncode()
    return json.loads(completed.stdout)


def probe_pair(name, fixture, profile):
    cli_rows = capture(
        f"{name}-cli", "diag", fixture, "--tcl-bin", cli,
        "--show-suppressed", "--dialect", profile,
    )["diagnostics"]
    result = capture(
        f"{name}-lsp", "lsp", "diagnostics", fixture, "--server-bin", server,
        "--settle", "--language-id", profile,
    )["result"]
    assert result["publish"] == "settled", result
    return cli_rows, result["diagnostics"]


for rows in probe_pair("tcl8.4", fixtures / "builtin-dict-ensemble.tcl", "tcl8.4"):
    version_warnings = [row for row in rows if row["code"] == "W002"]
    assert len(version_warnings) == 10, version_warnings
    assert {row["message"].split("'")[1] for row in version_warnings} == {"namespace ensemble", "dict"}
    assert all(row["code"] != "W001" for row in rows), rows
print("Tcl 8.4 CLI and settled LSP: ten W002 diagnostics, zero W001")

for rows in probe_pair("map-query", fixtures / "map-query.tcl", "tcl9.0"):
    warning_lines = [row["line1"] for row in rows if row["code"] == "W001"]
    assert warning_lines == [3, 9, 9], warning_lines
print("Tcl 9.0 CLI and settled LSP: W001 before addition and after restoration")

for rows in probe_pair(
    "namespace-restore", fixtures / "dict_map_configure_uses_the_visible_builtin.tcl", "tcl9.0"
):
    warning_lines = [row["line1"] for row in rows if row["code"] == "W001"]
    assert warning_lines == [7, 10], warning_lines
print("Tcl 9.0 CLI and settled LSP: W001 after each reachable restoration")

for rows in probe_pair(
    "ambiguity", fixtures / "deferred_dict_map_does_not_hide_ambiguous_subcommand.tcl", "tcl9.0"
):
    ambiguous = [row for row in rows if row["code"] == "W145"]
    assert len(ambiguous) == 1 and ambiguous[0]["line1"] == 3, ambiguous
    assert "incr" in ambiguous[0]["message"] and "info" in ambiguous[0]["message"], ambiguous
print("Tcl 9.0 CLI and settled LSP: W145 for the ambiguous call")

for rows in probe_pair(
    "explicit-subcommands", fixtures / "explicit-subcommands.tcl", "tcl9.0"
):
    warning_lines = [row["line1"] for row in rows if row["code"] == "W001"]
    assert warning_lines == [7, 9, 13], warning_lines
print("Tcl 9.0 CLI and settled LSP: W001 when explicit subcommands block the added keys")

for rows in probe_pair(
    "expanded-map", fixtures / "expanded-map.tcl", "tcl9.0"
):
    warning_lines = [row["line1"] for row in rows if row["code"] == "W001"]
    assert warning_lines == [6, 11], warning_lines
print("Tcl 9.0 CLI and settled LSP: W001 after both expanded map restorations")

for fixture, lines in (("abbreviated", [7, 11]), ("parameters", [5, 9])):
    for rows in probe_pair(fixture, fixtures / f"{fixture}.tcl", "tcl9.0"):
        warning_lines = [row["line1"] for row in rows if row["code"] == "W001"]
        assert warning_lines == lines, (fixture, warning_lines)
    print(f"Tcl 9.0 CLI and settled LSP: {fixture} control W001 lines {lines}")

for rows in probe_pair(
    "redirected-replace", fixtures / "redirected-replace.tcl", "tcl9.0"
):
    warning_lines = [row["line1"] for row in rows if row["code"] == "W001"]
    assert warning_lines == [6, 10, 13, 16], warning_lines
print("Tcl 9.0 CLI and settled LSP: W001 when dict replacement is redirected")

for rows in probe_pair(
    "opaque-dispatch", fixtures / "opaque-dispatch.tcl", "tcl9.0"
):
    warning_lines = [row["line1"] for row in rows if row["code"] == "W001"]
    assert warning_lines == [7, 11, 15], warning_lines
print("Tcl 9.0 CLI and settled LSP: W001 after opaque or missing dictionary dispatch")

for name, line in (("prefix", 7), ("backing", 5)):
    for rows in probe_pair(f"dict-{name}", fixtures / f"dict-{name}.tcl", "tcl9.0"):
        warning_lines = [row["line1"] for row in rows if row["code"] == "W001"]
        assert warning_lines == [line], (name, warning_lines)
    print(f"Tcl 9.0 CLI and settled LSP: dictionary {name} control W001 on line {line}")

for rows in probe_pair("nested-setters", fixtures / "nested-setters.tcl", "tcl9.0"):
    warning_lines = [row["line1"] for row in rows if row["code"] == "W001"]
    assert warning_lines == [8, 12], warning_lines
print("Tcl 9.0 CLI and settled LSP: W001 after both nested restorations")

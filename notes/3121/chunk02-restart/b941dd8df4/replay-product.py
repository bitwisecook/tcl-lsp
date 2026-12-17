import concurrent.futures
import csv
import json
import re
import subprocess
import sys
from pathlib import Path

root = Path.cwd()
probe = root / ".claude/skills/tcl-probe/tcl_probe.py"
target = root / "target/debug"
mode, out_arg = sys.argv[1:]
out = Path(out_arg)
out.mkdir(parents=True, exist_ok=True)
profiles = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"]
expected = {}
if mode == "recorded":
    fixture_root = Path("/tmp/tcl02-recorded")
    inputs = {sub.name: next(sub.iterdir()) for sub in fixture_root.iterdir() if sub.is_dir()}
    with (fixture_root / "expected.tsv").open() as stream:
        expected = {(r["case"], r["dialect"]): (
            r["cli_w210_1based"], r["cli_suppressed_w210_1based"], r["lsp_w210_0based"]
        ) for r in csv.DictReader(stream, delimiter="\t")}
else:
    fixtures = {
        "c279": "/tmp/tcl02-c279-fx",
        "2914": "/tmp/tcl02-2914-fx",
        "tcltest": "/tmp/tcl02-tcltest-fx",
        "array": "/tmp/tcl02-array-review",
        "scalar": "/tmp/tcl02-scalar-review",
        "ordered_min": "/tmp/tcl02-3121-min",
    }
    inputs = {file.stem: file for file in Path(fixtures[mode]).iterdir()}

def diagnostic_rows(rows, origin):
    def column(row):
        return row[f"line{origin}"], row[f"col{origin}"]
    def name(row):
        return re.search(r"Variable '(.*)' is", row["message"])[1]
    return ", ".join(f"{name(row)} {column(row)[0]}:{column(row)[1]}"
                     for row in sorted(rows, key=column)) or "∅"

def run(args):
    result = subprocess.run([sys.executable, str(probe), *args], capture_output=True, text=True, timeout=160)
    if result.returncode:
        raise RuntimeError(f"{result.args}: {result.returncode}: {result.stderr}: {result.stdout[:300]}")
    data = json.loads(result.stdout)
    assert not data["binary"]["stale"], data["binary"]
    return data

def cli(dialect):
    cli_data = run(["diag", "--json", "--require-fresh", "--show-suppressed",
                    "--code", "W210", "--dialect", dialect, "--tcl-bin", str(target / "tcl"),
                    *map(str, inputs.values())])
    (out / f"{dialect}.cli.json").write_text(json.dumps(cli_data, indent=2) + "\n")
    rows = {}
    for case, file in inputs.items():
        matches = [r for r in cli_data["diagnostics"] if Path(r["file"]).resolve() == file.resolve()]
        rows[case, dialect] = tuple(diagnostic_rows([r for r in matches if r["suppressed"] == suppressed], 1)
                                    for suppressed in (False, True))
    return rows

def lsp(case, dialect, file):
    # A separate root gives each document the same settle contract as the validator.
    isolated = out / "lsp" / case / dialect
    isolated.mkdir(parents=True, exist_ok=True)
    opened = isolated / file.name
    opened.write_bytes(file.read_bytes())
    data = run(["lsp", "diagnostics", str(opened), "--json", "--require-fresh", "--settle",
                "--language-id", dialect, "--server-bin", str(target / "tcl-lsp-server"),
                "--server-dir", str(isolated)])
    assert data["result"]["publish"] == "settled"
    (isolated / "result.json").write_text(json.dumps(data, indent=2) + "\n")
    rows = [r for r in data["result"]["diagnostics"] if r["code"] == "W210"]
    return (case, dialect), diagnostic_rows(rows, 0), diagnostic_rows(rows, 1)

with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
    cli_rows = {}
    for result in pool.map(cli, profiles):
        cli_rows.update(result)
    lsp_jobs = [(case, dialect, file) for case, file in inputs.items() for dialect in profiles]
    actual = {}
    for key, lsp_zero, lsp_one in pool.map(lambda args: lsp(*args), lsp_jobs):
        cli_one, suppressed = cli_rows[key]
        actual[key] = cli_one, suppressed, lsp_zero
        if cli_one != lsp_one:
            print("CLI/LSP mismatch", *key, cli_one, lsp_one, flush=True)

with (out / "product.tsv").open("w") as stream:
    writer = csv.writer(stream, delimiter="\t", lineterminator="\n")
    writer.writerow(["case", "dialect", "cli_w210_1based", "cli_suppressed_w210_1based", "lsp_w210_0based"])
    for key, values in sorted(actual.items()):
        writer.writerow((*key, *values))

if expected:
    assert actual.keys() == expected.keys()
    differences = [(key, expected[key], row) for key, row in actual.items() if row != expected[key]]
    for difference in differences:
        print("Receipt mismatch", *difference)
    print(f"{len(actual) - len(differences)}/{len(actual)} match the archived receipt")
    sys.exit(bool(differences))
else:
    print(f"Captured {len(actual)} fresh CLI and settled LSP pairs.")

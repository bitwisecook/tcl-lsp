import json
from pathlib import Path
import sys

stage = Path(sys.argv[1]).resolve()
rows = json.loads((stage / "comparisons.json").read_text())
relevant = {"target-order", "chunk05-controls"}
mismatches = []
scope_rows = 0

def starts(entries, mode):
    return [(entry[f"line{mode}"], entry[f"col{mode}"])
            for entry in entries if not entry.get("suppressed", False)]

for row in rows:
    fixture = row["fixture"]
    cli, lsp = starts(row["cli"], 1), starts(row["lsp"], 0)
    if cli != [(line + 1, col + 1) for line, col in lsp]:
        mismatches.append(("CLI/LSP", fixture, row["release"], cli, lsp))
    if fixture == "repros/exact.tcl":
        expected = [(1, 13), (2, 20), (3, 19)]
        if cli != expected:
            mismatches.append(("original", fixture, row["release"], cli, expected))
        scope_rows += 1
    elif (Path(fixture).parts[0] in relevant
          or fixture == "compound-concat/variable-index.tcl"
          or fixture.startswith("repros/exact-line-")):
        expected = 'could not find interpreter' in row["native"]["stderr"]
        if len(cli) != int(expected):
            mismatches.append(("target", fixture, row["release"], cli, row["native"]))
        scope_rows += 1

rewrite_file = stage / "rewrites.json"
if rewrite_file.exists():
    rewrites = json.loads(rewrite_file.read_text())
    for item in rewrites:
        if not item["matches"]:
            mismatches.append(("rewrite", item))
    print(f"{len(rewrites)} rewrite comparisons")
print(f"{len(rows)} settled LSP and CLI pairs, including {scope_rows} exact and target-order pairs")
for issue in mismatches:
    print(issue)
raise SystemExit(bool(mismatches))

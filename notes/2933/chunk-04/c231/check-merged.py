"""Summarise the clean C231 merge replay."""
from collections import Counter
import json
from pathlib import Path

root = Path(__file__).parent
rows = [json.loads(line) for line in (root / "merged.jsonl").read_text().splitlines()]
target = [row for row in rows if row["matching_or_generic"]]
assert len(rows) == 210
assert len(target) == 70
assert all(row["matches"] for row in target)
print(f"Rewrites: {sum(row['matches'] for row in target)}/{len(target)} matching and generic, "
      f"{sum(row['matches'] for row in rows)}/{len(rows)} including cross-profile")

def diagnostics(entries, offset=0):
    return Counter(
        (entry["line1"] + offset, entry["col1"], entry["code"], entry["message"])
        for entry in entries if entry["code"] and not entry.get("suppressed")
    )

probes = [json.loads(line) for line in (root / "merged-probes.jsonl").read_text().splitlines()]
assert len(probes) == 35
assert all(not row["cli"]["binary"]["stale"] and not row["lsp"]["binary"]["stale"] for row in probes)
baseline = json.loads((root / "baseline-diag.json").read_text())["diagnostics"]
for row in probes:
    cli = diagnostics(row["cli"]["diagnostics"])
    lsp = diagnostics(row["lsp"]["result"]["diagnostics"])
    expected = diagnostics((entry for entry in baseline if
                            Path(entry["file"]).name == row["fixture"] and
                            entry["dialect"] == row["dialect"]), offset=1)
    assert cli == lsp == expected, row["fixture"]
print(f"Fresh probe pairs: {len(probes)}/{len(probes)} match both surfaces and the baseline")

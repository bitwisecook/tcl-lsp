"""compare.py C — files whose tcl diag codes/positions or tcl opt output differ between base and head."""
import json, sys
from pathlib import Path
C = Path(sys.argv[1])
def diags(p):
    try:
        data = json.loads(p.read_text())
    except Exception as e:
        return ("unparsable", p.read_text()[:200])
    rows = []
    for f in data if isinstance(data, list) else [data]:
        for d in f.get("diagnostics", []):
            r = d.get("range", {}).get("start", {})
            rows.append((d.get("code"), r.get("line"), r.get("character"), d.get("message")))
    return sorted(rows, key=str)
keys = sorted(p.name[:-5] for p in (C / "base/diag").glob("*.json"))
diag_diff, opt_diff = [], []
for k in keys:
    b, h = diags(C / f"base/diag/{k}.json"), diags(C / f"head/diag/{k}.json")
    if b != h:
        lost = [r for r in b if r not in h]; gained = [r for r in h if r not in b]
        diag_diff.append((k, lost, gained))
    bo, ho = (C / f"base/opt/{k}.tcl").read_text(errors="replace"), (C / f"head/opt/{k}.tcl").read_text(errors="replace")
    if bo != ho:
        opt_diff.append(k)
print(f"files {len(keys)}; tcl diag differs in {len(diag_diff)}; tcl opt differs in {len(opt_diff)}")
for k, lost, gained in diag_diff:
    print(f"DIAG {k}: lost {len(lost)} gained {len(gained)}")
    for r in lost: print(f"  - {r[0]} {r[1]}:{r[2]} {str(r[3])[:150]}")
    for r in gained: print(f"  + {r[0]} {r[1]}:{r[2]} {str(r[3])[:150]}")
for k in opt_diff:
    print(f"OPT {k}")

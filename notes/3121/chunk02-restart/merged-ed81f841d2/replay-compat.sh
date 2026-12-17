#!/usr/bin/env bash
set -e -o pipefail
out=$(mkdir -p "$1" && cd "$1" && pwd -P)
audit=/private/tmp/tcl02-3121-audit
source scripts/dev/agent-build-env.sh
export TCL_LSP_TCL_BIN_DIR=/tmp/tcl02-3121-pins
python3 "$audit/notes/2954/chunk02-product/replay.py" --audit-root "$audit" --worktree "$PWD" --target-dir "$CARGO_TARGET_DIR" --output-dir "$out/3092" --expect-head "$(git rev-parse HEAD)" --lsp-dialect tcl8.6 --batch-cli C213 --batch-cli C220 --batch-cli C222 --batch-cli C33 --batch-cli C39 --batch-cli C198 --jobs 4 2>&1 | tee "$out/3092.log"
python3 "$audit/notes/2954/chunk02-product/summarise.py" "$out/3092" | tee "$out/3092/summary.md"
python3 - "$audit" "$out" <<'PY'
import csv,sys
from pathlib import Path
audit,out=map(Path,sys.argv[1:])
def load(path):
 with path.open() as stream: return list(csv.DictReader(stream,delimiter='\t'))
rows=load(out/'3092/results.tsv')
prior=load(audit/'notes/2954/chunk02-product/merged-b1051336/product/results.tsv')
assert len(rows)==len(prior)==280
assert all(row['cli_suppressed_w210_1based']=='∅' for row in rows)
assert all(row['cli_focussed_w211_verdict']=='match' for row in rows)
paired = [row for row in rows if row['dialect']=='tcl8.6']
assert len(paired)==56 and all(row['cli_lsp_focussed_parity']=='agree' for row in paired)
cols=['finding','fixture','dialect','cli_w210_1based','lsp_w210_0based','cli_focussed_w211_verdict']
assert all(k in rows[0] for k in cols),rows[0].keys()
def signatures(data): return {tuple(r[k] for k in cols) for r in data}
diff=signatures(rows)^signatures(prior)
assert not diff, sorted(diff)[:12]
print('All #3092 product names, C213 anchors and 56 settled LSP pairs match')
PY
python3 "$audit/notes/2960/chunk02-product/replay.py" --issue 2658 --audit "$audit" --worktree "$PWD" --bin-dir "$CARGO_TARGET_DIR/debug" --output "$out/3096" --dialect tcl8.6 --dialect tcl9.0 2>&1 | tee "$out/3096.log"
cmp "$audit/notes/2658/chunk02-product/candidate-results.tsv" "$out/3096/results.tsv"
for group in scalar recorded tcltest array; do
  python3 /tmp/tcl02-replay.py "$group" "$out/3113-$group"
done
for group in scalar recorded array; do
  cmp "/tmp/tcl02-3113-merged-$group/product.tsv" "$out/3113-$group/product.tsv"
done
cmp /tmp/tcl02-3113-merged-tcltest/product.tsv "$out/3113-tcltest/product.tsv"

#!/usr/bin/env bash
set -euo pipefail
source /tmp/tcl-batch-validation/env.sh
audit_out=/tmp/tcl-since-225/2733
cd /workspace/tcl-lsp
audit_server="$PWD/target/debug/tcl-lsp-server"
audit_probe=.claude/skills/tcl-probe/tcl_probe.py
audit_run=$(mktemp -d "$audit_out/new-product-verification.XXXXXX")
printf 'when CLIENT_DATA {\n    set c [clock s' > "$audit_run/unfinished.tcl"
printf 'when CLIENT_DATA {\n    set c {[clock s]}\n}\n' > "$audit_run/braced.tcl"
check() {
    local label=$1 file=$2 line=$3 col=$4
    python3 "$audit_probe" lsp completion "$file" "$line" "$col" --language-id tcl-irule --json --require-fresh --server-bin "$audit_server" > "$audit_run/$label.json"
}
check same-line "$audit_out/screenshot-same-line.tcl" 7 18
check multiline "$audit_out/screenshot-multiline.tcl" 8 15
check unfinished "$audit_run/unfinished.tcl" 1 18
check braced "$audit_run/braced.tcl" 1 19
printf 'when CLIENT_DATA {\n    set ignore [eval {rename clock {}}]\n    set c [clock s]\n}\n' > "$audit_run/nested-eval.tcl"
printf 'when CLIENT_DATA {\n    if {1} {eval {rename clock {}}}\n    set c [clock s' > "$audit_run/open-eval.tcl"
check nested-eval "$audit_run/nested-eval.tcl" 2 18
check open-eval "$audit_run/open-eval.tcl" 2 18
python3 - "$audit_run" <<'PY'
import json, sys
from pathlib import Path
root = Path(sys.argv[1])
for case in ["same-line","multiline","unfinished","braced","nested-eval","open-eval"]:
    result = json.loads((root / f"{case}.json").read_text())["result"]
    items = result.get("items", result.get("completions", [])) if isinstance(result, dict) else result
    details = {item["label"]: item.get("detail") for item in items}
    if case in {"braced", "nested-eval", "open-eval"}:
        assert "seconds" not in details and details.get("scan") != "Parse a date/time string.", details
    else:
        assert details == {"scan": "Parse a date/time string.", "seconds": "Return current time in seconds."}, details
    print(case, len(details), details.get("scan"), details.get("seconds"))
PY
printf 'Receipts %s\n' "$audit_run"

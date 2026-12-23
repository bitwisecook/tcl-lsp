#!/usr/bin/env bash
# replay3218.sh CHECKOUT OUT: pinned #3218 controls on the built checkout.
set -o pipefail
C=$1 O=$2; S=/tmp/claude-0/s/431848719114/scratchpad; A=/home/user/audit/notes; P=$A/2545/chunk-11; F=rust/tcl-vm/tests/data
mkdir -p "$O"; cd "$C" || exit 2
git log -1 --format='%H%n%T%n%P' > "$O/commit.txt"
sha256sum target/debug/{tcl,tclvm,tcl-lsp-server} target-rt/debug/examples/run_script > "$O/products.sha256"
# Only the manifest pins: the archived-build references are historical.
pinonly() { python3 -B - "$@" <<'P'
import sys,re,runpy,os
f=sys.argv[1];src=open(f).read()
src=re.sub(r'\(\s*"8\.6\.16".*?"core-9-1-b0"\),?\s*',"",src,flags=re.S)
sys.argv=sys.argv[1:];g={'__file__':f,'__name__':'__main__'}
exec(compile(src,f,'exec'),g)
P
}
go(){ local n=$1; shift; pinonly $A/3013/chunk-11/replay.py . $S/pin $S/none "$O/$n.json" "$@" > "$O/$n.txt" 2>&1; echo "$n rc=$? $(tail -1 "$O/$n.txt")"; }
go array --fixture $F/tclsh_parity/array_ensemble.tcl &
go locals --fixture $P/ordered-locals.tcl --engine tclvm &
go storage --fixture $F/array_default_storage.tcl --engine tclvm --profile 9.0 --profile 9.1 &
go element-alias-indexed-write --fixture $P/prep-5594cccae/element-alias-indexed-write.tcl --engine tclvm --profile 9.0 --profile 9.1 &
go linked-cells &
go c241-dict --fixture $F/tclsh_parity/builtin_dict_ensemble.tcl &
go c241-array-arity --fixture $P/prep-5594cccae/array-invocation-arity.tcl &
wait
python3 - "$O/c241-array-arity.json" "$P/prep-5594cccae/c241-array-arity.json" <<'PY'
import json,sys
a,b=[json.load(open(p))["comparisons"] for p in sys.argv[1:]]
print("array arity", "unchanged" if all(c in b for c in a) else "DIFFERS from the recorded preparation")
PY

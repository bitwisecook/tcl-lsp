#!/usr/bin/env bash
# replay3216.sh CHECKOUT OUT — the #3216 controls on the five manifest pins.
C=$(realpath "$1"); O=$2; S=/tmp/claude-0/s/431848719114/scratchpad; N=/home/user/audit/notes; mkdir -p "$O"
mkdir -p "$C/target/debug/examples"; [ -d "$C/target-rt" ] && ln -sf "$C/target-rt/debug/examples/run_script" "$C/target/debug/examples/run_script"
git -C "$C" log -1 --format='%H%n%T%n%P' > "$O/commit.txt"; (cd "$C"; sha256sum target/debug/tclvm target/debug/examples/run_script) > "$O/products.sha256"
export PIN="$S/pin"
# The archived-build references are historical (Decision 2026-12-20T11:46Z): keep only the manifest pins.
pinonly() { python3 -B - "$@" <<'P'
import sys,re,runpy,os
f=sys.argv[1];src=open(f).read()
src=re.sub(r'\(\s*"8\.6\.16".*?"core-9-1-b0"\),?\s*',"",src,flags=re.S)
sys.argv=sys.argv[1:];g={'__file__':f,'__name__':'__main__'}
exec(compile(src,f,'exec'),g)
P
}
run() { n=$1; shift; pinonly "$@" > "$O/$n.txt" 2>&1; echo "$n rc=$? $(tail -1 "$O/$n.txt")"; }
run frames $N/3008/chunk-11/replay.py "$C" $PIN $S/none "$O/frames.json" &
run uplevel $N/3008/chunk-11/direct-uplevel/replay.py "$C" $PIN "$O/direct-uplevel.json" &
wait
for x in linked-cells: tcloo-method:$N/3008/chunk-11/review-74280f363/tcloo-dynamic-method-frame.tcl tailcall:$N/3008/chunk-11/review-74280f363/tailcall-callers.tcl dict:$C/rust/tcl-vm/tests/data/tclsh_parity/builtin_dict_ensemble.tcl lifecycle:$C/rust/tcl-vm/tests/data/tclsh_parity/info_frame_lifecycle_methods.tcl alias:$N/3008/chunk-11/review-71a302c8d/aliased-definition-frame.tcl alias-prefixes:$N/3008/chunk-11/review-71a302c8d/aliased-definition-prefixes.tcl coroutine:$N/3008/chunk-11/prep-eb3dc1800/coroutine-source.tcl; do
  k=${x%%:*}; f=${x#*:}; run $k $N/3013/chunk-11/replay.py "$C" $PIN $S/none "$O/$k.json" ${f:+--fixture $f}
done

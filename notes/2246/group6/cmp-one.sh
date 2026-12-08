#!/bin/bash
# cmp-one.sh OUTDIR BASEBIN NEWBIN FILE : compare tcl opt and tcl diag --json between two binaries
out=$1; base=$2; new=$3; f=$4
key=$(echo "$f" | md5sum | cut -c1-12)
for mode in opt diag; do
  if [ $mode = opt ]; then args=(opt --dialect tcl8.6 "$f"); else args=(diag --json --dialect tcl8.6 "$f"); fi
  timeout 120 "$base" "${args[@]}" > "$out/$key.$mode.base" 2>/dev/null; b=$?
  timeout 120 "$new" "${args[@]}" > "$out/$key.$mode.new" 2>/dev/null; n=$?
  if ! cmp -s "$out/$key.$mode.base" "$out/$key.$mode.new" || [ $b != $n ]; then echo "DIFF $mode $b $n $key $f"; else rm -f "$out/$key.$mode.base" "$out/$key.$mode.new"; fi
done

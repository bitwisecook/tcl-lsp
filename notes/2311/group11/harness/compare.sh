#!/usr/bin/env bash
# compare.sh OUTDIR TAG [releases...] — compare TAG-* against c-* for stdout/stderr/status.
set -u
out=$1; tag=$2; shift 2
releases=("$@"); [ ${#releases[@]} -eq 0 ] && releases=(8.4 8.5 8.6 9.0 9.1)
rc=0
for r in "${releases[@]}"; do
  line="$r $tag:"
  for k in stdout stderr status; do
    if cmp -s "$out/c-$r.$k" "$out/$tag-$r.$k"; then line+=" $k=same"; else line+=" $k=DIFF"; rc=1; fi
  done
  echo "$line"
done
exit $rc

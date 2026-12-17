#!/usr/bin/env bash
# corpus_one.sh BIN OUTDIR FILE : W210-only json for one file, 20s cap
out=$2/$(echo "$3" | tr '/' '_').json
timeout 20 "$1" diag --dialect tcl8.6 --json "$3" > "$out" 2>/dev/null || echo '[]' > "$out.timeout"

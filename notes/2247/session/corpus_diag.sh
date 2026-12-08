#!/usr/bin/env bash
# usage: corpus_diag.sh BIN OUTDIR ; runs tcl diag --json per file under dialect tcl8.6
bin=$1; out=$2; mkdir -p "$out"
cd /home/user/tcl-lsp/tmp
xargs -a /tmp/claude-0/s/369323533401/scratchpad/corpus.txt -P 8 -I{} sh -c '
  f="{}"; o="'"$out"'/$(echo "$f" | tr / _).json"
  timeout 60 "'"$bin"'" diag --json --dialect tcl8.6 "$f" > "$o" 2>/dev/null; echo $? > "$o.rc"'

#!/usr/bin/env bash
bin=$1; out=$2; mkdir -p "$out"; cd /home/user/tcl-lsp/tmp
xargs -a /tmp/claude-0/s/369323533401/scratchpad/corpus.txt -P 8 -I{} sh -c '
  f="{}"; o="'"$out"'/$(echo "$f" | tr / _).tcl"
  timeout 60 "'"$bin"'" opt --dialect tcl8.6 "$f" > "$o" 2>"$o.err"; echo $? > "$o.rc"'

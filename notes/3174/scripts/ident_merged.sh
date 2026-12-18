#!/bin/bash
S=/tmp/claude-0/s/013768028653/scratchpad; f="$1"
d=tcl8.6; case "$f" in *tcl90*|*practcl90*) d=tcl9.0;; esac
k=$(echo -n "$f" | md5sum | cut -c1-12)
timeout 600 $S/bin/merged-5f2833b8/tcl diag --json --dialect $d "$f" > $S/ident/$k.merged.out 2>/dev/null; echo $? >> $S/ident/$k.merged.out
if cmp -s $S/ident/$k.rust-4409034e.out $S/ident/$k.merged.out; then echo "SAME $f"; else echo "DIFF $f"; fi

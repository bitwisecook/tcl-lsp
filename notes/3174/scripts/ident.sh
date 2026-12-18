#!/bin/bash
# usage: ident.sh FILE -> prints "SAME|DIFF|ERR file"
S=/tmp/claude-0/s/013768028653/scratchpad; f="$1"
d=tcl8.6; case "$f" in *tcl90*|*practcl90*) d=tcl9.0;; esac
k=$(echo -n "$f" | md5sum | cut -c1-12)
for b in rust-4409034e fix1; do timeout 600 $S/bin/$b/tcl diag --json --dialect $d "$f" > $S/ident/$k.$b.out 2>$S/ident/$k.$b.err; echo $? >> $S/ident/$k.$b.out; done
if cmp -s $S/ident/$k.rust-4409034e.out $S/ident/$k.fix1.out; then echo "SAME $f"; else echo "DIFF $f"; fi

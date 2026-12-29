#!/bin/bash
# link built binaries into the steward's layout
B=/tmp/steward/bin
for v in 8.4 8.5 8.6 9.0 9.1; do [ -x ~/.local/bin/tclsh$v ] && ln -sf ~/.local/bin/tclsh$v $B/tclsh$v; done
for f in /home/user/bin/*-*; do n=$(basename $f); t=${n##*-}
 case $n in tcl-lsp-server-*) d=lsp-$t;; f5-query-*) d=f5-$t;; *) d=$n;; esac; ln -sf $f $B/$d; done; ls $B

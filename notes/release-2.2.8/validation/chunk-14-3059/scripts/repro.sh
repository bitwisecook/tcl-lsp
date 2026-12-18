#!/bin/bash
# usage: repro.sh BINDIR ROOTDIR
B=$1; R=$2
rm -rf $R; mkdir -p $R/home $R/w $R/ext/lib
echo 'proc outproc {} { return out }' > $R/ext/lib/out.tcl
(cd $R/ext/lib && echo 'auto_mkindex . out.tcl' | tclsh8.6)
printf 'lappend auto_path %s/ext/lib\nputs [outproc]\n' $R > $R/w/main.tcl
cd $R/w
HOME=$R/home $B/tcl report main.tcl:2:7 --root $R/w -o $R/pos.md; echo rc=$?
HOME=$R/home $B/tcl report main.tcl --root $R/w -o $R/nopos.md
grep -n "$R/ext" $R/pos.md $R/nopos.md
echo "file:// count pos: $(grep -c 'file://' $R/pos.md) nopos: $(grep -c 'file://' $R/nopos.md)"
grep -n 'external\]' $R/pos.md
HOME=$R/home $B/tcl report --replay $R/pos.md; echo replay-pos rc=$?
HOME=$R/home $B/tcl report --replay $R/nopos.md; echo replay-nopos rc=$?

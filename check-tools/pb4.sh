#!/bin/bash
# pb4.sh NEW OLD CHECKDIR: corpus, optimiser, return and list sets
export PATH=/tmp/steward/bin:$PATH; N=$1; B=$2; O=$3; R=/home/user/tcl-lsp/check-tools; mkdir -p $O
m(){ echo "== $1 $(date -u +%H:%M)"; }
for x in "tcl /tmp/r/files-tcl -tcl" "src /tmp/steward/run/files-src " "wide /tmp/steward/run/files-wide -wide"; do set -- $x; FILES=$2 SUF=$3 python3 $R/rawc.py /tmp/r/raw10 $N $B > $O/raw-$1.txt 2>&1; m "raw $1"; grep "^==\|Error" $O/raw-$1.txt; done
python3 $R/optfmt.py $N $B > $O/optfmt.txt 2>&1; m optfmt; tail -n 4 $O/optfmt.txt | cut -c1-300
cd /tmp/r/wlz; BIN=/home/user/bin KNOWN=1 T=k$N J=2 python3 p.py 8.6 $N $B v227 > $O/wlist-known.txt 2>&1; m wlist; grep "LOST\|NEW" $O/wlist-known.txt | cut -c1-120
for q in "1 8.6" "2 9.0"; do set -- $q; mkdir -p /tmp/r/wlg; cp /tmp/sps/run/wlist/*.py /tmp/r/wlg/; done
cd /tmp/r/wdyn; for q in "91 8.6" "92 9.0"; do set -- $q; SEED=$1 N=400 python3 p.py $2 $N $B v227 > $O/wdyn-$1.txt 2>&1; m wdyn$1; grep LOST $O/wdyn-$1.txt; done
cd /tmp/r/wbrk; for q in "8.6 21 0.5" "9.0 22 0.5"; do set -- $q; TWO=$3 SHOW=40 SEED=$2 N=3000 python3 gen.py $1 $N $B v227 > $O/wbrk-$1-$2.txt 2>&1; m "wbrk $1"; grep "^==" $O/wbrk-$1-$2.txt; done
python3 one.py v227 $B $N > $O/wbrk-one.txt 2>&1; m return; head -4 $O/wbrk-one.txt; tail -n 1 $O/wbrk-one.txt
cd /tmp/sps/run/wsw; for w in "8.6" "9.0" "8.6 -glob" "8.6 --"; do python3 sw.py $N $B $w > "$O/wsw-$w.txt" 2>&1; m "wsw $w"; tail -n 3 "$O/wsw-$w.txt" | cut -c1-300; done
cd /tmp/sps/run/wret; for s in p.py r.py; do python3 $s $N > $O/wret-$s.txt 2>&1; m "wret $s"; tail -n 2 $O/wret-$s.txt | cut -c1-200; done
echo ALLDONE

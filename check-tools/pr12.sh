#!/bin/bash
# pr12.sh TAG OLD CHECKDIR: checks of pull request 12 after build12.sh
export PATH=/tmp/steward/bin:$PATH; N=$1; B=$2; O=$3; R=/home/user/tcl-lsp/check-tools; mkdir -p $O
a(){ bash $R/edits12.sh $N $O; cd /tmp/r; for i in 0 1; do python3 offer.py /home/user/bin/tcl-lsp-server-$N /tmp/r/of-$N-$i.json /tmp/r/flh0$i; done; echo LANEA; }
b(){ cd /tmp/r/wbrk; for q in "8.6 1 0" "9.0 2 0" "8.6 3 0.85" "9.0 4 0.85"; do set -- $q; TWO=$3 SHOW=400 SEED=$2 N=4000 python3 gen.py $1 $N $B v227 > $O/wbrk-$1-$2.txt 2>&1; echo "== wbrk $q"; grep -v "^   " $O/wbrk-$1-$2.txt; done
 for x in "src " "wide -wide"; do set -- $x; FILES=/tmp/steward/run/files-$1 SUF=$2 python3 $R/rawc.py /tmp/r/raw10 $N $B > $O/raw-$1.txt 2>&1; tail -1 $O/raw-$1.txt; done
 cd /tmp/r/wlz; BIN=/home/user/bin KNOWN=1 T=k$N J=1 python3 p.py 8.6 $N $B v227 > $O/wlist-known.txt 2>&1; grep "LOST\|NEW" $O/wlist-known.txt | cut -c1-90
 cd /tmp/r/wdyn; SEED=83 N=400 python3 p.py 8.6 $N $B v227 > $O/wdyn-83.txt 2>&1; grep LOST $O/wdyn-83.txt; echo LANEB; }
a > /tmp/log/a-$N.out 2>&1 & b > /tmp/log/b-$N.out 2>&1 & wait

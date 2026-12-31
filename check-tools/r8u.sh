# 8's repair: r8u.sh TAG ; three lanes, the new forms first
N=${1:-p8u}; until grep -q "built\|FAILED" /tmp/log/build-$N.out; do sleep 2; done; O=/home/user/out/check-304d8eae; mkdir -p $O; S=/home/user/bin/tcl-lsp-server-$N; W=/mnt/project-files/release-2.2.8; cd $W/wways
for x in nosuch two_sets; do T=$(mktemp -d /tmp/r/sXXXX); python3 small/$x.py $T; echo "== $x $(ls $T | wc -l) programs, with W308: $(/home/user/bin/tcl-$N diag --dialect tcl8.6 $T/*.tcl 2>/dev/null | grep W308 | sed 's#:.*##;s#.*/##' | sort -u | tee $O/small-$x.txt | wc -l)"; done
warn(){ while [ $# -gt 0 ]; do f=$O/$1-warn-$2.txt; EV=$4 SEED=$2 N=80 J=1 python3 $1.py warn $3 $N p8r v227 > $f 2>&1; echo "== $1 warn $2 $3 EV=$4 $(grep "^p\|^v\|^LOST" $f | tr '\n' '|')"; shift 4; done; }
ren(){ while [ $# -gt 0 ]; do f=$O/$1-ren-$2.txt; EV=$4 SEED=$2 N=60 J=2 python3 $1.py $S $3 > $f 2>&1; echo "== $1 ren $2 $3 EV=$4 $(grep TOTAL $f)"; shift 4; done; }
oo(){ cd $W/woren; for q in "601 0 8.6" "602 1 9.0,9.1" "605 0 8.6"; do set -- $q; [ $2 = 1 ] && export NINE=1 || unset NINE; SEED=$1 N=125 J=2 python3 gen.py $S $3 > $O/woren-$1.txt 2>&1; echo "== woren $1 $(grep TOTAL $O/woren-$1.txt)"; done; unset NINE; cd small; for f in s*.py; do python3 $f $S 8.6 > $O/small-${f%.py}.txt 2>&1; echo "== $f $(grep TOTAL $O/small-${f%.py}.txt)"; done; }
warn gen2 1 8.6 "" gen2 2 9.0 "" gen2 3 9.1 "" gen 31 8.6 1 gen 32 9.0 1 gen2 4 8.6 "" gen 1 8.6 "" gen 33 9.1 1 gen2 5 9.0 "" &
ren gen2 1 8.6 "" gen2 2 9.0,9.1 "" gen2 3 8.6 "" gen2 4 9.0,9.1 "" gen2 5 8.6 "" gen2 6 9.0,9.1 "" &
(ren gen 41 8.6 1 gen 42 9.0,9.1 1 gen 11 8.6 "" gen 43 8.6 1 gen 12 9.0,9.1 ""; oo) & wait; echo R8UDONE

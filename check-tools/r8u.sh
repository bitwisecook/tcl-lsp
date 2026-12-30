# 8's repair: r8u.sh TAG ; build must be done. Three lanes at a time.
N=${1:-p8u}; O=/home/user/out/check-$N; mkdir -p $O; S=/home/user/bin/tcl-lsp-server-$N; W=/mnt/project-files/release-2.2.8; cd $W/wways
for x in two_sets nosuch; do T=$(mktemp -d /tmp/r/sXXXX); python3 small/$x.py $T; echo "== $x $(ls $T | wc -l) programs, with W308: $(/home/user/bin/tcl-$N diag --dialect tcl8.6 $T/*.tcl 2>/dev/null | grep W308 | sed 's#:.*##;s#.*/##' | sort -u | tee $O/small-$x.txt | wc -l)"; done
python3 small/later_set.py $S 8.6 > $O/small-later_set.txt; echo "== later_set $(grep TOTAL $O/small-later_set.txt)"
warn(){ while [ $# -gt 0 ]; do f=$O/ways-warn-$1.txt; EV=$3 SEED=$1 N=100 J=2 python3 gen.py warn $2 $N p8r v227 > $f 2>&1; echo "== warn $1 $2 EV=$3 $(grep "^p\|^v\|^LOST" $f | tr '\n' '|')"; shift 3; done; }
ren(){ while [ $# -gt 0 ]; do f=$O/ways-ren-$1.txt; EV=$3 SEED=$1 N=60 J=2 python3 gen.py $S $2 > $f 2>&1; echo "== ren $1 $2 EV=$3 $(grep TOTAL $f)"; shift 3; done; }
oo(){ cd $W/woren; for q in "601 0 8.6" "602 1 9.0,9.1" "605 0 8.6"; do set -- $q; [ $2 = 1 ] && export NINE=1 || unset NINE; SEED=$1 N=125 J=2 python3 gen.py $S $3 > $O/woren-$1.txt 2>&1; echo "== woren $1 $(grep TOTAL $O/woren-$1.txt)"; done; unset NINE; cd small; for f in s*.py; do python3 $f $S 8.6 > $O/small-${f%.py}.txt 2>&1; echo "== $f $(grep TOTAL $O/small-${f%.py}.txt)"; done; }
warn 1 8.6 "" 2 9.0 "" 31 8.6 1 32 9.0 1 33 9.1 1 34 8.6 1 & ren 11 8.6 "" 41 8.6 1 42 9.0,9.1 1 12 9.0,9.1 "" 43 8.6 1 & oo & wait; echo R8UDONE

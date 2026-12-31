# rename sets on 35c93f7cba (p10q, incremental)
N=p10q; until grep -q "$N .*built\|FAILED" /tmp/log/build-$N.out; do sleep 1; done; grep -q "BUILD FAILED" /tmp/log/build-$N.out && exit 1
O=/home/user/out/check-35c93f7c; mkdir -p $O; W=/mnt/project-files/release-2.2.8; S=/home/user/bin/tcl-lsp-server-$N; Z=$W/wways/small; ln -sf $S /tmp/steward/bin/lsp-$N
z(){ (cd $Z; PART=$2 J=1 python3 $1.py $S 8.6 > $O/$1-${2%/*}.txt 2>&1; echo "== $1 $2 $(grep TOTAL $O/$1-${2%/*}.txt)"); }
m(){ (cd $W/woren/stable; python3 same.py $1 $S 8.6 > $O/same-$2.txt 2>&1; echo "== same $2 $(grep '^SAME' $O/same-$2.txt || tail -1 $O/same-$2.txt)"); }
n(){ (cd /mnt/project-files/tcloo/return-values; PART=$1/4 J=1 python3 nsmove.py $S 8.6 > $O/nsmove-$1.txt 2>&1; echo "== nsmove $1 $(grep TOTAL $O/nsmove-$1.txt)"); }
q1(){ (cd /tmp/steward/run/wret; TCLSH=/tmp/steward/bin/tclsh8.6 J=1 python3 r7.py $N > $O/r7.txt 2>&1; echo "== r7"; cut -c1-300 $O/r7.txt); n 0; z r4 0/4; z r3 0/3; }
q2(){ (cd $Z; python3 w308.py 8.6 $N p10y v227 > $O/w308.txt 2>&1; echo "== w308"; grep "^==\|programs" $O/w308.txt); (cd $Z; J=1 python3 r2.py $S 8.6 > $O/r2.txt 2>&1; echo "== r2 $(grep TOTAL $O/r2.txt)"); n 1; z r4 1/4; z r3 1/3; }
q3(){ n 2; z r4 2/4; z r3 2/3; z direct 0/2; }
q4(){ n 3; z r4 3/4; z direct 1/2; for q in "gen2 81" "gen 82"; do set -- $q; (cd $W/wways; SEED=$2 N=40 J=1 python3 $1.py $S 8.6 > $O/$1-$2.txt 2>&1; echo "== $q $(grep TOTAL $O/$1-$2.txt)"); done; }
q1 & q2 & q3 & q4 & wait; echo RENDONE
s1(){ for i in 0 1; do PART=$i/4 m $Z/r4.py r4-$i; done; PART=0/2 m $Z/r3.py r3-0; }
s2(){ for i in 2 3; do PART=$i/4 m $Z/r4.py r4-$i; done; PART=1/2 m $Z/r3.py r3-1; }
s3(){ SEED=61 N=60 m $W/woren/gen.py woren-61; SEED=62 N=60 m $W/wways/gen.py wways-62; }
s4(){ SEED=63 N=60 m $W/wways/gen2.py gen2-63; for i in 0 1; do PART=$i/2 TIMES=3 m /mnt/project-files/tcloo/return-values/nsmove.py nsmove-$i; done; TIMES=6 m var.py var; }
[ -n "$WAITSAME" ] && until [ -e /tmp/log/timing-done ]; do sleep 2; done
s1 & s2 & s3 & s4 & wait; echo R10QDONE

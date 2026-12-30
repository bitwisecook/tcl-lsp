#!/bin/bash
# finalz.sh TAG OLD OUT : hang check and W210 sets for 6's final head
N=$1; B=$2; O=/home/user/out/$3; mkdir -p $O; H=/mnt/project-files/release-2.2.8/wtst/hang; export PATH=/tmp/steward/bin:$PATH J_=/home/user/scripts/j.sh; for b in $N $B; do ln -sf /home/user/bin/tcl-$b /tmp/steward/bin/tcl-$b; done
cd /tmp/r/hang; (for f in $H/files/8.5.00280.tcl $PWD/{walk,small,tiny,min,plain}.tcl; do ./rep.sh 50 10 $f 8.6 $N:diag $N:opt; done; python3 $H/srv.py $N 10 30 $H/files/8.5.00280.tcl {walk,small,tiny,min,plain}.tcl; python3 $H/rec.py 8 300 2 6 diag $N; python3 $H/rec.py 9 200 1 6 opt $N; python3 $H/var.py 9 300 1 6 diag $N) > $O/hang.txt 2>&1; echo "== hang done"
export J=4; for q in "11 8.6 700" "12 9.0 300" "13 8.4 300"; do set -- $q; (cd /tmp/steward/run/wdyn; SEED=$1 N=$3 python3 p.py $2 $N $B) > $O/wdyn-$2.txt 2>&1; sed -n 1,2p $O/wdyn-$2.txt; done
$J_ $O wnest-8.6 wnest python3 p.py 8.6 $N $B; $J_ $O wcatch-8.6 wcatch python3 p.py 8.6 $N $B p5h
C=/home/user/out/tcllib-cache; J=4 python3 /home/user/scripts/allc.py $N $B > $O/tcllib.txt 2>&1; SUF=-wide FILES=/tmp/steward/run/files-wide J=4 python3 /home/user/scripts/allc.py $N $B > $O/tcllib-wide.txt 2>&1; tail -qn1 $O/tcllib.txt $O/tcllib-wide.txt
for x in w2290 wdwith wmay wtop w3594; do $J_ $O $x-8.6 $x python3 p.py 8.6 $N $B; done
for x in walias wtaint wsock; do $J_ $O $x $x python3 p.py $N $B; done
for V in 9.0 8.4; do $J_ $O wnest-$V wnest python3 p.py $V $N $B; $J_ $O wcatch-$V wcatch python3 p.py $V $N $B p5h; done
python3 $H/times.py 150 tcl8.6 /home/user/tcl-lsp/tmp/tk8.6.18/tests $N > $O/tk-run.txt 2>&1; python3 $H/warn.py $N $B > $O/tk-warnings.txt 2>&1; tail -n1 $O/tk-warnings.txt | cut -c1-300
echo FINALZDONE

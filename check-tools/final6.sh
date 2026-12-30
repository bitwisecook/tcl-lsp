#!/bin/bash
# final6.sh TAG OUT : short proof for 6's final head, against p6n (warnings) and p5h (time)
N=$1; O=/home/user/out/$2; mkdir -p $O; H=/mnt/project-files/release-2.2.8/wtst/hang; export PATH=/tmp/steward/bin:$PATH
ln -sf /home/user/bin/tcl-$N /tmp/steward/bin/tcl-$N; ln -sf /home/user/bin/tcl-p6n /tmp/steward/bin/tcl-p6n
cd /tmp/r/hang; (for f in $H/files/8.5.00280.tcl $PWD/{walk,small,tiny,min,plain}.tcl; do ./rep.sh 100 10 $f 8.6 $N:diag $N:opt; done; python3 $H/srv.py $N 10 50 $H/files/8.5.00280.tcl {walk,small,tiny,min,plain}.tcl) > $O/hang.txt 2>&1; echo "== hang files done"
(python3 $H/rec.py 5 400 2 5 diag $N; python3 $H/rec.py 6 300 1 5 opt $N; python3 $H/var.py 7 500 1 5 diag $N) > $O/rec.txt 2>&1; echo "== rec done"
C=/home/user/out/tcllib-cache; cp -n $C/p6n-r1.json $C/p6n.json; cp -n $C/p6n-r1-wide.json $C/p6n-wide.json
J=4 python3 /home/user/scripts/allc.py $N p6n > $O/tcllib.txt 2>&1; SUF=-wide FILES=/tmp/steward/run/files-wide J=4 python3 /home/user/scripts/allc.py $N p6n > $O/tcllib-wide.txt 2>&1; tail -qn1 $O/tcllib.txt $O/tcllib-wide.txt
J_=/home/user/scripts/j.sh; for x in walias wtaint wsock; do $J_ $O $x $x python3 p.py $N p6n; done; N=800 SEED=7 $J_ $O wcarry-8.6 wcarry python3 p.py 8.6 $N p6n; echo "== taint done"
python3 $H/times.py 150 tcl8.6 /home/user/tcl-lsp/tmp/tk8.6.18/tests $N > $O/tk-run.txt 2>&1; python3 $H/warn.py $N p6n > $O/tk-warnings.txt 2>&1; tail -n1 $O/tk-warnings.txt | cut -c1-300
J=2 python3 /home/user/scripts/tkratio.py 2 $N p5h > $O/tk-times.txt 2>&1; head -14 $O/tk-times.txt
J=2 python3 /home/user/scripts/tltime.py 1 $N p5h > $O/tcllib-times.txt 2>&1; cat $O/tcllib-times.txt
echo FINALDONE

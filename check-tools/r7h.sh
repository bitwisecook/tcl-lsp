# 7's joined head 4897fe229e (p7h) against its last candidate (p7z): analyser lane and runtime lane
until grep -q "p7h runtime\|p7h BUILD" /tmp/log/b7h.log; do sleep 2; done
N=p7h; R=p7z; D=check-4897fe22; O=/home/user/out/$D; mkdir -p $O; J_=/home/user/scripts/j.sh; for x in tcl tclvm run_script; do ln -sf /home/user/bin/$x-$N /tmp/steward/bin/$x-$N; done; export PATH=/tmp/steward/bin:$PATH
(for x in walias wtaint wsock; do $J_ $D $x $x python3 p.py $N $R; done; SEED=21 N=700 $J_ $D wcarry-8.6 wcarry python3 p.py 8.6 $N $R
J=2 python3 /home/user/scripts/allc.py $N $R > $O/tcllib.txt 2>&1; SUF=-wide FILES=/tmp/steward/run/files-wide J=2 python3 /home/user/scripts/allc.py $N $R > $O/tcllib-wide.txt 2>&1; tail -qn1 $O/tcllib.txt $O/tcllib-wide.txt | cut -c1-400
$J_ $D wcatch-8.6 wcatch python3 p.py 8.6 $N p5oc; H=/mnt/project-files/release-2.2.8/wtst/hang; cd /tmp/r/hang; (python3 $H/rec.py 51 200 1 6 diag $N; python3 $H/var.py 53 200 1 6 diag $N) > $O/hang.txt 2>&1; tail -n2 $O/hang.txt; echo ANADONE) &
i=0; for V in 8.4 8.5 8.6 9.0 9.1; do i=$((i+1)); SEED=6$i N=60 J=2 $J_ $D wevict-$V wevict python3 p.py $V $N $R; SEED=41 $J_ $D wlink-$V wlink python3 p.py $V $N $R; [ $V = 8.4 ] || { SEED=41 $J_ $D wdict-$V wdict python3 p.py $V $N $R; $J_ $D wdict-big-$V wdict python3 big.py $V $N $R; }; $J_ $D own-rt-$V own python3 rt.py $V $N $R; V=$V $J_ $D wrt-$V wrt python3 p.py 13/24 vm-$N vm-$R rs-$N rs-$R; done
/home/user/scripts/oo.sh $D $N; echo "== oo"; wait; echo R7HDONE

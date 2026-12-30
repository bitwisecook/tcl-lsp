#!/bin/bash
# final7.sh TAG SIX FIVE OLDRT OUT : 7's candidate against 6 (warnings, opt), 5 (wcatch) and an older 7 (runtimes)
N=$1; B=$2; F=$3; R=$4; D=$5; O=/home/user/out/$D; mkdir -p $O; H=/mnt/project-files/release-2.2.8/wtst/hang; W=/mnt/project-files/release-2.2.8; export PATH=/tmp/steward/bin:$PATH J_=/home/user/scripts/j.sh
for t in $N $B $F $R; do for x in tcl tclvm run_script; do [ -e /home/user/bin/$x-$t ] && ln -sf /home/user/bin/$x-$t /tmp/steward/bin/$x-$t; done; done
cd /tmp/r/hang; (for f in $H/files/8.5.00280.tcl $PWD/{walk,small,tiny,min,plain}.tcl; do ./rep.sh 50 10 $f 8.6 $N:diag $N:opt; done; python3 $H/srv.py $N 10 30 $H/files/8.5.00280.tcl {walk,small,tiny,min,plain}.tcl; python3 $H/rec.py 31 300 2 6 diag $N; python3 $H/rec.py 32 200 1 6 opt $N; python3 $H/var.py 33 300 1 6 diag $N) > $O/hang.txt 2>&1; echo "== hang: $(grep -c "hung 0\|no answer 0\|hung programs 0" $O/hang.txt) of $(wc -l < $O/hang.txt) lines clean"
for x in walias wtaint wsock; do $J_ $D $x $x python3 p.py $N $B; done; for q in "7 8.6" "8 9.0"; do set -- $q; SEED=$1 N=700 $J_ $D wcarry-$2 wcarry python3 p.py $2 $N $B; done
i=500; for V in 8.4 8.5 8.6 9.0 9.1; do i=$((i+1)); SEED=$i $J_ $D wparen-$V wparen python3 p.py $V $N $B; SEED=$((i+400)) $J_ $D wparen-new-$V wparen python3 p.py $V $N $B; done
python3 $W/wparen/boolword.py $N $B > $O/boolword.txt 2>&1; echo "== boolword"; grep -h wrong $O/boolword.txt | cut -c1-90
$J_ $D wcatch-8.6 wcatch python3 p.py 8.6 $N $F $B; $J_ $D wnest-8.6 wnest python3 p.py 8.6 $N $B
(for f in $W/wcatch/tcltest-42/*.tcl; do echo "$(basename $f) $(/home/user/bin/tcl-$N diag --enable W210 --dialect tcl8.6 $f 2>/dev/null | grep -c W210)"; done) > $O/tcltest-42.txt; echo "== 42: $(awk '$2>0' $O/tcltest-42.txt | wc -l) of $(wc -l < $O/tcltest-42.txt) warn"
for f in $W/wparen/panic-dollar-at-end.tcl; do for c in diag opt minify; do /home/user/bin/tcl-$N $c --dialect tcl8.6 $f >/dev/null 2>$O/panic-$c.err; echo "panic $c rc $? $(grep -c panicked $O/panic-$c.err)"; done; done | tee $O/panic.txt
for V in 8.6 9.0 8.4; do SEED=9 $J_ $D wtst-$V wtst python3 p.py $V $N $B; done
J=4 python3 /home/user/scripts/allc.py $N $B > $O/tcllib.txt 2>&1; SUF=-wide FILES=/tmp/steward/run/files-wide J=4 python3 /home/user/scripts/allc.py $N $B > $O/tcllib-wide.txt 2>&1; tail -qn1 $O/tcllib.txt $O/tcllib-wide.txt | cut -c1-400
echo ANALYSERDONE
for V in 8.4 8.5 8.6 9.0 9.1; do $J_ $D own-rt-$V own python3 rt.py $V $N $R; SEED=31 $J_ $D wlink-$V wlink python3 p.py $V $N $R; [ $V = 8.4 ] || { SEED=31 $J_ $D wdict-$V wdict python3 p.py $V $N $R; $J_ $D wdict-big-$V wdict python3 big.py $V $N $R; }; V=$V $J_ $D wrt-$V wrt python3 p.py 11/24 vm-$N vm-$R rs-$N rs-$R; done
/home/user/scripts/oo.sh $D $N; echo "== oo"; tail -12 $O/oo-suite-$N.txt | cut -c1-200
python3 $H/times.py 150 tcl8.6 /home/user/tcl-lsp/tmp/tk8.6.18/tests $N > $O/tk-run.txt 2>&1; python3 $H/warn.py $N $B > $O/tk-warnings.txt 2>&1; tail -n1 $O/tk-warnings.txt | cut -c1-300
echo FINAL7DONE

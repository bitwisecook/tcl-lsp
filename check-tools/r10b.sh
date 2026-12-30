# 10's head a21272c6f2 (p10b) against 9's c8177fe965 (p9)
true
N=p10b; R=p9; D=check-a21272c6; O=/home/user/out/$D; mkdir -p $O; J_=/home/user/scripts/j.sh; W=/mnt/project-files/release-2.2.8; H=$W/wtst/hang; export PATH=/tmp/steward/bin:$PATH; ln -sf /home/user/bin/tcl-$N /tmp/steward/bin/tcl-$N
T=/home/user/tcl-lsp/tmp
lane1(){ J=2 python3 /home/user/scripts/allc.py $N $R > $O/tcllib.txt 2>&1; SUF=-wide FILES=/tmp/steward/run/files-wide J=2 python3 /home/user/scripts/allc.py $N $R > $O/tcllib-wide.txt 2>&1; tail -qn1 $O/tcllib.txt $O/tcllib-wide.txt | cut -c1-600
for q in "tcl86 tcl8.6 tcl8.6.18" "tk86 tcl8.6 tk8.6.18" "tcl90 tcl9.0 tcl9.0.5" "tk90 tcl9.0 tk9.0.5" "tcl91 tcl9.1 tcl9.1.0" "tk91 tcl9.1 tk9.1.0"; do set -- $q; J=2 python3 $H/times.py 200 $2 $T/$3/tests $N $R > $O/$1-run.txt 2>&1; echo "== $1"; head -2 $O/$1-run.txt | cut -c1-200; done; python3 $H/warn.py $N $R > $O/suite-warnings.txt 2>&1; tail -n1 $O/suite-warnings.txt | cut -c1-600; echo LANE1DONE; }
lane2(){ $J_ $D wcatch-8.6 wcatch python3 p.py 8.6 $N $R; $J_ $D wnest-8.6 wnest python3 p.py 8.6 $N $R; $J_ $D w2290 w2290 python3 p.py 8.6 $N $R; for x in walias wtaint wsock; do $J_ $D $x $x python3 p.py $N $R; done; SEED=24 N=700 $J_ $D wcarry-8.6 wcarry python3 p.py 8.6 $N $R; for V in 8.6 9.0; do SEED=81${V%.*} $J_ $D wparen-$V wparen python3 p.py $V $N $R; SEED=30 $J_ $D wtst-$V wtst python3 p.py $V $N $R; done; echo LANE2DONE; }
lane1 & lane2 & wait; echo R10DONE

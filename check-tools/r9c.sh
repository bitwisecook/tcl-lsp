# 9's complete head b76e5cb981 (p9c) against c8177fe965 (p9)
until grep -q "p9c runtime" /tmp/log/build-p9c.out; do sleep 2; done; grep -q FAILED /tmp/log/build-p9c.out && exit 1
N=p9c; R=p9; D=check-b76e5cb9; O=/home/user/out/$D; mkdir -p $O; J_=/home/user/scripts/j.sh; export PATH=/tmp/steward/bin:$PATH; for x in tcl tclvm run_script; do ln -sf /home/user/bin/$x-$N /tmp/steward/bin/$x-$N; done
H=/mnt/project-files/release-2.2.8/wtst/hang; T=/home/user/tcl-lsp/tmp
a(){ for q in "tcl86 tcl8.6 tcl8.6.18" "tk86 tcl8.6 tk8.6.18" "tcl90 tcl9.0 tcl9.0.5" "tk90 tcl9.0 tk9.0.5" "tcl91 tcl9.1 tcl9.1.0" "tk91 tcl9.1 tk9.1.0"; do set -- $q; J=2 python3 $H/times.py 200 $2 $T/$3/tests $N $R p7h > $O/$1-run.txt 2>&1; echo "== $1"; head -3 $O/$1-run.txt | cut -c1-200; done; for o in $R p7h; do python3 $H/warn.py $N $o > $O/suite-warnings-$o.txt 2>&1; tail -n1 $O/suite-warnings-$o.txt | cut -c1-600; done; echo ADONE; }
b(){ J=1 python3 /home/user/scripts/allc.py $N $R > $O/tcllib.txt 2>&1; SUF=-wide FILES=/tmp/steward/run/files-wide J=1 python3 /home/user/scripts/allc.py $N $R > $O/tcllib-wide.txt 2>&1; tail -qn1 $O/tcllib.txt $O/tcllib-wide.txt | cut -c1-500; echo TDONE; }
c(){ for V in 8.6 8.4 8.5 9.0 9.1; do J=1 $J_ $D wopen-$V wopen python3 p.py $V $N $R; done; echo CDONE; }
a & b & c & wait; echo R9CDONE

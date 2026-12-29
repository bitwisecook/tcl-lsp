#!/bin/bash
# full.sh OUT NAME BASE [part]: every set of check.sh with NAME against BASE, one output file per set
O=$1; P=$2; shift 2; NB="$*"; N=$1; J=/home/user/scripts/j.sh; p=${NB// /-}
a(){ $J $O w3582-$p w3582 python3 p.py 8.6 $NB; $J $O w3582-tok82-$p w3582 python3 tok82.py $NB
 $J $O wargs-once-$p wargs python3 once.py 8.6 $NB; $J $O wargs-nsren-$p wargs python3 nsren.py 8.6 $NB
 for t in refs comp2 inl; do $J $O wlsp-$t-$p wlsp python3 $t.py $NB; done
 $J $O w2290-$p w2290 python3 p.py 8.6 $NB; $J $O wmay-$p wmay python3 p.py 8.6 $NB; }
b(){ $J $O wtop-$p own python3 wtopb.py 8.6 $NB; $J $O w3544-rt-$p w3544 python3 rt.py $NB; $J $O walias-$p walias python3 p.py $NB; $J $O w3571-$p w3571 python3 p.py 8.6 $NB; $J $O wtaint-$p wtaint python3 p.py $NB; }
c(){ for x in "w3428 5/8" "w3419 7/11" "w3414 6/9" "wmin 27/40"; do set -- $x; $J $O $1-$p $1 python3 p.py $2 $NB; done
 $J $O i3438-$p i3438 python3 n.py 8.6 $NB; for V in 8.6 9.0; do $J $O i03-$V-$p i03 python3 p.py $V $NB; done; }
d(){ RT=; for b in $NB; do RT="$RT vm-$b"; done; for b in $NB; do RT="$RT rs-$b"; done; for V in 8.4 8.5 8.6 9.0 9.1; do export V; $J $O wrt-$V-$p wrt python3 p.py 7/24 $RT; $J $O own-rt-$V-$p own python3 rt.py $V $NB; done; }
e(){ for V in 8.4 8.5 8.6 9.0 9.1; do export V; $J $O w2544-$V-$p w2544 python3 p.py 3/7 $NB; done; }
o(){ for V in 8.6 9.0 8.4; do $J $O own-ns-$V-$p own python3 ns.py $V $NB; $J $O own-w210-$V-$p own python3 w210.py $V $NB; done; }
t(){ cd /tmp/steward; mkdir -p /home/user/out/$O; TO=900 python3 /home/user/scripts/allw.py $NB > /home/user/out/$O/tcllib-$p.txt 2>&1; tail -1 /home/user/out/$O/tcllib-$p.txt; }
for x in $P; do $x; done

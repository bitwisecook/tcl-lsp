#!/bin/bash
# check.sh NAME BASE: the sets for bin/tcl-NAME, bin/lsp-NAME, bin/tclvm-NAME against the same of BASE. Output: compare with README.md
N=$1; B=$2; cd /tmp/steward; export PATH=/tmp/steward/bin:$PATH; for d in run/*/; do mkdir -p $d/t; done
echo "== tcllib"; python3 run/allw.py $N $B; cd run
s(){ echo "== $1 $2"; (cd $1; shift; "$@") 2>&1 | cut -c1-1500; }
s w3582 python3 p.py 8.6 $N $B; s w3582 python3 tok82.py $N $B
s wargs python3 once.py 8.6 $N $B; s wargs python3 nsren.py 8.6 $N $B
s wlsp python3 refs.py $N; s wlsp python3 comp2.py $N; s wlsp python3 inl.py $N
s wtop python3 p.py 8.6 $N $B; s w2290 python3 p.py 8.6 $N $B; s wmay python3 p.py 8.6 $N $B; s w3544 python3 rt.py $N $B; s walias python3 p.py $N $B
s wnest python3 p.py 8.6 $N $B; s w3571 python3 p.py 8.6 $N $B; s wtaint python3 p.py $N $B
for x in "w3428 5/8" "w3419 7/11" "w3414 6/9" "wmin 27/40"; do set -- $x; s $1 python3 p.py $2 $N $B; done
s i3438 python3 n.py 8.6 $N; for V in 8.6 9.0; do s i03 python3 p.py $V $N $B; done
for V in 8.4 8.5 8.6 9.0 9.1; do export V; s wrt python3 p.py 7/24 vm-$N vm-$B rs-$N rs-$B; s w2544 python3 p.py 3/7 $N; done
for i in 1 5 9; do export SHARE=$i/12; s wflow python3 p.py 8.6 $N $B; done; unset SHARE
for V in 9.0 8.6; do s w3594 python3 p.py $V $N $B; done; s w3594 python3 sel.py 8.6 $N
export SHARE=2/9; s wnsb python3 p.py 8.6 $N $B; unset SHARE

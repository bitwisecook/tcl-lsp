until grep -q "p11v.*built\|FAILED" /tmp/log/build-p11v.out; do sleep 1; done; grep -q "BUILD FAILED" /tmp/log/build-p11v.out && { echo KFAIL; exit; }
N=p11v; O=/home/user/out/check-409ee486; mkdir -p $O; W=/mnt/project-files/release-2.2.8/woo11; export J=4 SHOW=99999 LOST=1; cd /tmp
for V in 9.0 8.6 9.1; do ONLY='^k(slot|form|formd|formc|info|sf)\.' python3 $W/p.py $V $N p10q > $O/kept-$V.txt 2>&1; echo "kept $V"; done
for V in 9.0 8.6 9.1; do ONLY='^(opx|opm|slot|slotx)\.' python3 $W/p.py $V $N p10q > $O/small-$V.txt 2>&1; echo "small $V"; done; echo SMALLDONE
for V in 9.0 8.6 9.1; do ONLY='^(cls|inh|fwd|sing|obj|name.*|help[a-z0-9]*)\.' SEED=3 N=2500 python3 $W/p.py $V $N p10q > $O/rnd-$V.txt 2>&1; echo "rnd $V"; done; echo RNDDONE
T=/tmp/r/raw10; for x in "src " "wide -wide"; do set -- $x; FILES=/tmp/steward/run/files-$1 SUF=$2 python3 /home/user/scripts/rawc.py $T $N p10z > $O/raw-$1.txt 2>&1; done
sed "s/'p11w'/'$N'/" /tmp/r/tl90.py > /tmp/r/tl90v.py; python3 /tmp/r/tl90v.py > $O/tcllib-9.txt 2>&1; echo KDONE

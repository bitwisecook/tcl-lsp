cd /tmp; O=/home/user/out/check-860b3b8f; W=/mnt/project-files/release-2.2.8/woo11; export SHOW=99999 J=4
for V in 9.0 8.6 9.1; do python3 $W/fwd.py $V p11w p10q > $O/forward-$V.txt 2>&1; echo "fwd $V"; done
for V in 8.6 9.1; do ONLY='^(cls|inh|fwd|sing|help[a-z0-9]*)\.' SEED=2 N=3000 python3 $W/p.py $V p11w p10q > $O/rnd-$V.txt 2>&1; echo "rnd $V"; done
echo VDONE

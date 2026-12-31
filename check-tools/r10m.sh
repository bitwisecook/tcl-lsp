# 10's head 31c5fbb9ac (p10m, really clean build): Tcllib against 9 with 8 (p9ek), refactorings, runtimes against 9's b76e5cb981 (p9c)
N=p10m; until grep -q "$N .*built\|FAILED" /tmp/log/build-$N.out; do sleep 1; done; grep -q "BUILD FAILED" /tmp/log/build-$N.out && exit 1
D=check-31c5fbb9; O=/home/user/out/$D; mkdir -p $O; W=/mnt/project-files/release-2.2.8; B=/home/user/bin; export BIN=$B; S=$B/tcl-lsp-server-$N
T=/tmp/r/raw10; mkdir -p $T; cp -n /home/user/out/check-9with8/raw-p9ek*.json $T/
t(){ for x in "files-src src" "files-wide wide"; do set -- $x; s=; [ $2 = wide ] && s=-wide; FILES=/tmp/steward/run/$1 SUF=$s python3 /home/user/scripts/rawc.py $T $N p9ek > $O/raw-$2.txt 2>&1; echo "== $2 exit $?"; grep '^==' $O/raw-$2.txt; done; echo LANET; }
a(){ cd $W/wact; for V in 8.6 9.0; do J=1 python3 op.py $S $V > $O/op-$V.txt 2>&1; echo "== op $V $(grep "programs {" $O/op-$V.txt)"; J=1 python3 ext.py $S $V > $O/ext-$V.txt 2>&1; echo "== ext $V $(grep "programs {" $O/ext-$V.txt)"; done; echo LANEA; }
t & a & wait; echo SHORTDONE
until grep -q "runtime ok\|runtime FAILED" /tmp/log/build-$N.out; do sleep 1; done
for x in tcl tclvm run_script; do for t in $N p9c; do ln -sf $B/$x-$t /tmp/steward/bin/$x-$t; done; done; export PATH=/tmp/steward/bin:$PATH; J_=/home/user/scripts/j.sh; R=p9c
v(){ V=$1; s=$2; SEED=9$s N=40 J=1 $J_ $D wevict-$V wevict python3 p.py $V $N $R; [ $V = 8.4 ] || SEED=53 $J_ $D wdict-$V wdict python3 p.py $V $N $R; $J_ $D own-rt-$V own python3 rt.py $V $N $R; V=$V $J_ $D wrt-$V wrt python3 p.py $((s+8))/24 vm-$N vm-$R rs-$N rs-$R; SEED=53 $J_ $D wlink-$V wlink python3 p.py $V $N $R; }
(v 8.6 1; v 8.4 5) & (v 9.0 2) & (v 8.5 3) & (v 9.1 4) & wait; /home/user/scripts/oo.sh $D $N; echo R10MDONE

N=p10y; until grep -q "$N .*built\|FAILED" /tmp/log/build-$N.out; do sleep 1; done; grep -q "BUILD FAILED" /tmp/log/build-$N.out && exit 1
O=/home/user/out/check-51df2e36; mkdir -p $O; W=/mnt/project-files/release-2.2.8; S=/home/user/bin/tcl-lsp-server-$N
(cd $W/woren/stable; TIMES=8 J=1 python3 same.py var.py $S 8.6 > $O/same-var.txt 2>&1; echo "== same var $(tail -1 $O/same-var.txt)"; J=1 python3 var.py $S 8.6 > $O/var.txt 2>&1; echo "== var $(grep TOTAL $O/var.txt)") &
(cd $W/woren/stable; for s in 61 71; do SEED=$s N=60 python3 same.py ../gen.py $S 8.6 > $O/same-$s.txt 2>&1; echo "== same $s $(tail -1 $O/same-$s.txt)"; done) &
wait
for x in "files-src src" "files-wide wide"; do set -- $x; s=; [ $2 = wide ] && s=-wide; FILES=/tmp/steward/run/$1 SUF=$s python3 /home/user/scripts/rawc.py /tmp/r/raw10 $N p10m > $O/raw-$2.txt 2>&1; echo "== $2 exit $?"; grep '^==' $O/raw-$2.txt; done; echo R10YDONE

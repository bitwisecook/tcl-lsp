N=p10ff; until grep -q "$N .*built\|FAILED" /tmp/log/build-$N.out; do sleep 1; done; O=/home/user/out/check-9fd837e4; mkdir -p $O; W=/mnt/project-files/release-2.2.8; S=/home/user/bin/tcl-lsp-server-$N; export PATH=/tmp/steward/bin:$PATH; cd /tmp
python3 $W/wshare/sources/p.py $N > $O/sources.txt 2>&1; echo SRC
(ulimit -v 8000000; SEED=1 N=60 J=1 python3 $W/wcomp/p.py $S 8.6 > $O/completion-1.txt 2>&1; SEED=2 N=60 J=1 python3 $W/wcomp/p.py $S 9.0 > $O/completion-2.txt 2>&1; echo COMP) &
(EARLY=1 SEED=7 N=24 STEPS=10 J=1 python3 $W/wsync/p.py $S 8.6 > $O/sync-7.txt 2>&1; CLOSE=1 EARLY=1 SEED=9 N=30 STEPS=10 J=1 python3 $W/wsync/p.py $S 8.6 > $O/sync-9.txt 2>&1; echo SYNC) &
(SEED=2 N=150 J=1 python3 $W/wshare/p.py $S 8.6 > $O/share-2.txt 2>&1; for x in link proc oo; do (cd $W/wunrel; KIND=$x N=8 J=1 python3 p.py $S 8.6 > $O/unrel-$x.txt 2>&1); done; echo SHARE) & wait
T=/tmp/r/raw10; for x in "src " "wide -wide"; do set -- $x; FILES=/tmp/steward/run/files-$1 SUF=$2 python3 /home/user/scripts/rawc.py $T $N f11b > $O/raw-$1.txt 2>&1; done; echo RAW
python3 /home/user/tcl-lsp/check-tools/optfmt.py $N f11b > $O/optfmt.txt 2>&1; echo FFDONE

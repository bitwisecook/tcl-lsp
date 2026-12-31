# nx.sh TAG CHECKDIR : a further head after bc8f362d84: the session with `list` first (once to its end, once cancelled in the slow phase), then names, ::csv::join, all rename sets
N=$1; D=$2; O=/home/user/out/$D; mkdir -p $O /tmp/r/nx-$N; W=/mnt/project-files/release-2.2.8; X=/tmp/r/nx-$N; P=$W/wbig/block2.py; S=/home/user/bin/tcl-lsp-server-$N; cd /tmp; export PATH=/tmp/steward/bin:$PATH
(NAMES=tree,type,list python3 -u $W/wbig/names.py $N $X/session.json > $O/session.txt 2>&1; echo SESSION; timeout 900 python3 -u $P $N none 400 $O/stacks-none.txt > $O/block-none.txt 2>&1; timeout 900 python3 -u $P $N cancel 150 $O/stacks-cancel.txt > $O/block-cancel.txt 2>&1; echo JOIN) &
(NAMES=tree,type,list CANCEL=list:60 python3 -u $W/wbig/names.py $N $X/cancel.json > $O/session-cancel.txt 2>&1; echo SESSIONCANCEL; python3 -u $W/wbig/names.py $N $X/names.json > $O/names-all.txt 2>&1; echo NAMESALL) &
wait
python3 $W/wshare/sources/p.py $N > $O/sources.txt 2>&1; echo SRC
(EARLY=1 SEED=7 N=24 STEPS=10 J=1 python3 $W/wsync/p.py $S 8.6 > $O/sync-7.txt 2>&1; echo SYNC) &
(SEED=2 N=150 J=1 python3 $W/wshare/p.py $S 8.6 > $O/share-2.txt 2>&1; echo SHARE) &
bash /tmp/log/final11.sh $N $D names > $O/names.txt 2>&1 & wait; echo NXDONE

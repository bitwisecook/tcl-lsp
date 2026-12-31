# nh.sh TAG CHECKDIR : new head after 9fd837e41a: the slow rename in five cases, one server at a time, then all rename sets of today beside each other
N=$1; O=/home/user/out/$2; mkdir -p $O; W=/mnt/project-files/release-2.2.8; S=/home/user/bin/tcl-lsp-server-$N; P=$W/wbig/block2.py; cd /tmp; export PATH=/tmp/steward/bin:$PATH
b(){ timeout 900 python3 -u $P $N $1 $2 $O/stacks-$3.txt > $O/block-$3.txt 2>&1; }
b none 600 none; b cancel 60 cancel; b edit 60 edit; b two 90 two; EDIT=proc b only 180 proc; echo BLOCKDONE
NAMES=2 IDLE=1 LIM=400 python3 -u $W/wbig/big.py tcllib $N > $O/times.txt 2>&1; echo TIMESDONE
python3 $W/wshare/sources/p.py $N > $O/sources.txt 2>&1; echo SRC
(EARLY=1 SEED=7 N=24 STEPS=10 J=1 python3 $W/wsync/p.py $S 8.6 > $O/sync-7.txt 2>&1; echo SYNC) &
(SEED=2 N=150 J=1 python3 $W/wshare/p.py $S 8.6 > $O/share-2.txt 2>&1; echo SHARE) &
bash /tmp/log/final11.sh $N $2 names > $O/names.txt 2>&1 & wait; echo NHDONE

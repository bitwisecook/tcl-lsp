# stab.sh TAG OUTDIR: every rename of the method sets asked three times, answers compared
S=/home/user/bin/tcl-lsp-server-$1; O=$2; mkdir -p $O; W=/mnt/project-files/release-2.2.8; cd $W/woren/stable
g(){ python3 same.py $1 $S 8.6 > $O/same-$2.txt 2>&1; echo "== same $2 $(grep '^SAME' $O/same-$2.txt || tail -1 $O/same-$2.txt)"; }
(for i in 0 1; do PART=$i/4 g $W/wways/small/r4.py r4-$i; done; SEED=61 N=60 g $W/woren/gen.py woren-61; SEED=64 N=60 g $W/wways/gen.py wways-64) &
(for i in 2 3; do PART=$i/4 g $W/wways/small/r4.py r4-$i; done; SEED=62 N=60 g $W/wways/gen.py wways-62; SEED=63 N=60 g $W/wways/gen2.py gen2-63) &
(for i in 0 1; do PART=$i/2 g $W/wways/small/r3.py r3-$i; done) & wait; echo STABDONE

until grep -q LANE2DONE /tmp/log/r10b-run.log; do sleep 3; done
S=/home/user/bin/tcl-lsp-server-p10b; O=/home/user/out/check-a21272c6; W=/mnt/project-files/release-2.2.8/woren
cd $W; for q in "701 0 8.6" "702 1 9.0,9.1" "703 0 8.6" "704 1 9.0,9.1"; do set -- $q; if [ $2 = 1 ]; then export NINE=1; else unset NINE; fi; SEED=$1 N=250 J=2 python3 gen.py $S $3 > $O/woren-$1.txt 2>&1; echo "== woren $1 $3"; grep "BREAK\|BASE\|ok" $O/woren-$1.txt | tail -3 | cut -c1-300; done; unset NINE
cd small; for f in s*.py; do for V in 8.6 9.0; do python3 $f $S $V > $O/small-${f%.py}-$V.txt 2>&1; echo "== $f $V $(tail -1 $O/small-${f%.py}-$V.txt | cut -c1-250)"; done; done
cd /mnt/project-files/chunk-14/oo-rename; for V in 8.6 9.0; do python3 oogen.py $S $V > $O/oogen-$V.txt 2>&1; echo "== oogen $V $(tail -1 $O/oogen-$V.txt | cut -c1-300)"; done; echo REN10DONE

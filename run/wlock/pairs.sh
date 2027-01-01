# pairs.sh OUT "seeds" SECS [VAR=..]... : the same storms on the new and the old build, one after another
O=$1; S=$2; T=$3; shift 3
for s in $S; do for b in 1 0; do env "$@" timeout 1200 python3 storm.py /home/user/bin/tcl-lsp-server-p10k$b $s $T; done; done > $O 2>&1; echo DONE >> $O

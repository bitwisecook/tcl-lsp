# two.sh BUILD OUT "seeds" SECS: two storms at a time, stacks kept when a request stays unanswered
printf '%s\n' $3 | HOLD=/tmp/log/hold FILES=${FILES:-40} THR=${THR:-240} xargs -P 2 -I{} sh -c "HOLD=/tmp/log/hold-$1-{} timeout 1500 python3 storm.py /home/user/bin/tcl-lsp-server-$1 {} $4 > $2.{} 2>&1"; cat $2.* > $2; rm -f $2.*; echo DONE >> $2

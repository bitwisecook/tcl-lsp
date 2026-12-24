S=/tmp/claude-0/s/409314351984/scratchpad; L=$S/gates; cd /home/user/wproc; . $S/env.sh; git rev-parse --short=9 HEAD
stage() { n=$1; shift; "$@" > $L/$n.log 2>&1; r=$?; echo "exit $r" >> $L/$n.log; echo "$n exit $r $(date -u +%H:%MZ)"; return $r; }
stage 3245-rust-check make rust-check || exit 1
stage 3245-server cargo test --no-fail-fast -p tcl-lsp-server; r=$?
grep -hE '^test result' $L/3245-server.log | awk '{p+=$4;f+=$6} END{print p" passed "f" failed"}'; grep -h '\.\.\. FAILED' $L/3245-server.log; [ $r = 0 ] || exit 1
cp target/debug/tcl-lsp-server $S/srv3245 2>/dev/null
find target/debug -type f -perm -u+x -size +40M ! -name '*.*' -delete
stage 3245-prep-pr make prep-pr NPROC=4

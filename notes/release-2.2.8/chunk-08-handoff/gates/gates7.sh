# #3019 gates, after gates6
S=/tmp/claude-0/s/409314351984/scratchpad; L=$S/gates; while pgrep -f gates8.sh >/dev/null; do sleep 20; done
cd /home/user/tcl-lsp; . $S/env.sh; git rev-parse --short=9 HEAD
stage() { n=$1; shift; "$@" > $L/$n.log 2>&1; r=$?; echo "exit $r" >> $L/$n.log; echo "$n exit $r $(date -u +%H:%MZ)"; return $r; }
stage 3019c-rust-check make rust-check || exit 1
stage 3019c-tests cargo test --no-fail-fast -p tcl-lexer -p tcl-registry -p tcl-compiler -p tcl-lsp-db -p tcl-lsp-core -p tcl-lsp-server; r=$?
grep -hE '^test result' $L/3019c-tests.log | awk '{p+=$4;f+=$6} END{print p" passed "f" failed"}'; grep -h '\.\.\. FAILED' $L/3019c-tests.log; [ $r = 0 ] || exit 1
find target/debug -type f -perm -u+x -size +40M ! -name '*.*' -delete
stage 3019c-prep-pr make prep-pr NPROC=4

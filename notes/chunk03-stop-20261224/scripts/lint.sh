S=/tmp/claude-0/s/054335200927/scratchpad; W=/home/user/wt-3229; cd $W; source scripts/dev/agent-build-env.sh
flags='-D warnings -A clippy::assert_is_empty'; echo "flags: $flags"
for t in base-rust merged-3230 merged-3229 merged-3235; do
  H=$(git -C /home/user/$t rev-parse HEAD); git checkout -q --detach $H
  cargo clippy -p tcl-compiler -p tcl-lsp-core -p tcl-lsp-db -p tcl-cli --all-targets -- $flags > $S/log/lint-$t.log 2>&1; r=$?
  cargo fmt --all -- --check >/dev/null 2>&1; echo "$t $(git rev-parse --short HEAD) clippy $r fmt $?"; grep -E '^error' -A3 $S/log/lint-$t.log | head -16
done

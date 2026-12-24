S=/tmp/claude-0/s/431848719114/scratchpad
cd /home/user/w3296; source scripts/dev/agent-build-env.sh >/dev/null; export LC_ALL=C.UTF-8 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_TEST_OPT_LEVEL=1
cargo build --locked -p tcl-cli 2>&1 | grep -E '^error|Finished'; cp target/debug/tcl $S/bin/tcl-3296
for b in tcl-3355 tcl-3296; do for v in 8.4 8.5 8.6 9.0 9.1; do o=; for f in $S/kt/*.tcl; do $S/bin/$b opt --profile full --dialect tcl$v $f > /dev/shm/kt.tcl; cmp -s <($S/pin/tclsh$v < $f 2>&1) <($S/pin/tclsh$v < /dev/shm/kt.tcl 2>&1) || o="$o $(basename $f .tcl)"; done; echo "$b $v wrong:$o"; done; done
cargo test --locked -p tcl-compiler --test value_transfer_witnesses 2>&1 | grep -aE '^test result|panicked|^error' -A3
cargo test --locked -p tcl-cli --test value_transfers_cli_diag 2>&1 | grep -aE '^test result|panicked|^error' -A3
cargo test --locked -p tcl-cli --test computed_expressions_cli_opt 2>&1 | grep -aE '^test result|panicked|^error' -A3

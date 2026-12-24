S=$1; cd /home/user/tcl-lsp; source scripts/dev/agent-build-env.sh; export LC_ALL=C.UTF-8 
export CARGO_TARGET_DIR=$PWD/target/opt1 CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
cargo test -p tcl-cli --test miscompile_cli_opt > $S/mc.log 2>&1; echo "miscompile EXIT $?"; grep '\.\.\. FAILED\|panicked\|^error\|^tclsh' -A6 $S/mc.log | head -60
cp target/opt1/debug/tcl $S/bin/tcl-idx
STEP=2 python3 $S/t3439/gen.py $S/bin/tcl-idx 9.0 > $S/t3439/m.txt; echo "3439: $(tail -1 $S/t3439/m.txt)"
STEP=2 python3 $S/t3425/gen.py $S/bin/tcl-idx 8.6 > $S/t3425/m.txt; echo "3425: $(tail -1 $S/t3425/m.txt)"
bash $S/suite.sh $PWD $S/suite3439.log; echo "$(tail -n1 $S/suite3439.log) ok=$(grep -c '^test result: ok' $S/suite3439.log)"; grep '\.\.\. FAILED\|panicked\|^error' $S/suite3439.log | head
cargo test -p tcl-cli --no-fail-fast > $S/ct-tcl-cli.log 2>&1; echo "tcl-cli EXIT $?"; grep '\.\.\. FAILED\|panicked\|^error' $S/ct-tcl-cli.log | head -20
echo ALLDONE

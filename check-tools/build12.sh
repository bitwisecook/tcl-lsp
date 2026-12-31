#!/bin/bash
# build.sh TAG=SHA... : clean workspace build of each head, one after another
cd /home/user/build || exit 1
export CARGO_TARGET_DIR=/home/user/target CARGO_INCREMENTAL=0 CARGO_PROFILE_CI_DEBUG=0 RUSTC_WRAPPER=
for a in "$@"; do PK="-p tcl-cli -p tcl-lsp-server -p tcl-vm-cli -p f5-cli"; BN="tcl tcl-lsp-server tclvm f5-query"; case $a in p10f=*|p10j=*|p10m=*|p10z=*|f11*=*) ;; rt12=*) PK="-p tcl-vm-cli"; BN=tclvm;; p4j*|p5o*|w210*|p10*|p8s*|p8u*|p8v*|p8w*|p9d*|p9*|old8be*|c17*|jt*|p3*) PK="-p tcl-cli -p tcl-lsp-server"; BN="tcl tcl-lsp-server";; esac; t=${a%%=*}; s=${a#*=}
  git checkout -q --detach "$s" || { echo "FAIL checkout $t"; continue; }
  ln -sfn /home/user/tcl-lsp/tmp tmp
  scripts/dev/sync-bigip-control-rs.sh || echo "sync failed $t"
  cargo clean --workspace --profile ci 2>&1 | tail -1
  b=$(date +%s)
  if cargo build --locked --profile ci $PK > /tmp/log/build-$t.log 2>&1; then
    for x in $BN; do cp $CARGO_TARGET_DIR/ci/$x /home/user/bin/$x-$t; done
    echo "$t $s built $(( $(date +%s)-b ))s "
  else echo "$t BUILD FAILED"; tail -30 /tmp/log/build-$t.log; fi
  case $BN in *tclvm*) ;; *) continue;; esac
  if (cd runtime/rust && CARGO_TARGET_DIR=/home/user/target-rt cargo clean 2>/dev/null; CARGO_TARGET_DIR=/home/user/target-rt cargo build --release --example run_script $RTF) > /tmp/log/rt-$t.log 2>&1; then
    cp /home/user/target-rt/release/examples/run_script /home/user/bin/run_script-$t; echo "$t runtime ok"
  else echo "$t runtime FAILED"; tail -20 /tmp/log/rt-$t.log; fi
  df -h /home | tail -1
done

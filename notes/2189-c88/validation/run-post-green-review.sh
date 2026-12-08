#!/usr/bin/env bash
set -euo pipefail
cd /workspace/tcl-lsp
session=/tmp/tcl-since-225/2189/c88-session
root=/tmp/tcl-since-225/2733/c93-session
until rg -q '^green: 50 rows checked; native differences=0; standalone differences=0$' "$session/run-green.log"; do
    if [[ -z $(ps -p 2714797 -o stat=) ]]; then exit 1; fi
    sleep 10
done
bash "$session/replay-frames.sh" green | tee "$session/frame-product-green.tsv"
stat -c '%y %s %n' target/debug/tclvm target/debug/examples/run_script > "$session/green-products.txt"
sha256sum target/debug/tclvm target/debug/examples/run_script >> "$session/green-products.txt"

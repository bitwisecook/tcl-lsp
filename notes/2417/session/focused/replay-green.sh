#!/usr/bin/env bash
set -euo pipefail
p=$1
cargo build -q -p tcl-cli -p tcl-lsp-server --target x86_64-unknown-linux-gnu 2>&1 | tee "$p/build-final.log"
cli="$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/debug/tcl"
server="$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/debug/tcl-lsp-server"
probe=.claude/skills/tcl-probe/tcl_probe.py
for version in 8.6 9.0; do
    python3 "$probe" diag "$p/witness.tcl" "$p/control.tcl" --dialect "tcl$version" --oracle --show-suppressed --require-fresh --json --tcl-bin "$cli" >"$p/green-$version-cli.json"
    for file in witness control; do
        python3 "$probe" lsp diagnostics "$p/lsp-workspace/$file.tcl" --settle --language-id "tcl$version" --require-fresh --json --server-dir "$p/lsp-workspace" --server-bin "$server" >"$p/green-$version-$file-lsp.json"
    done
done
for file in witness control namespaces; do
    "$cli" explore --source "$(cat "$p/$file.tcl")" --show interproc --text --no-colour >"$p/green-$file-explore.out" 2>"$p/green-$file-explore.err"
    "$cli" dataflow --source "$(cat "$p/$file.tcl")" --dialect tcl8.6 --json >"$p/green-$file-dataflow.json" 2>"$p/green-$file-dataflow.err"
done

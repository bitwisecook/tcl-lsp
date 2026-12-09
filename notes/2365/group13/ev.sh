#!/usr/bin/env bash
# ev.sh LABEL — build tcl + tcl-lsp-server from the main checkout's tree, then CLI and settled-LSP diagnostics per case.
S=/tmp/claude-0/s/176655956270/scratchpad/c2365
cd /home/user/tcl-lsp
cargo build -p tcl-cli --bin tcl -p tcl-lsp-server --bin tcl-lsp-server > "$S/build-$1.log" 2>&1 || { echo "build failed"; exit 1; }
echo "# $1: tree $(git rev-parse --short HEAD) $(git status --short | tr '\n' ' ')"
for f in "$S"/c[0-9]-*.tcl; do
  echo "## $(basename "$f")"; cat "$f"
  echo "\$ tcl_probe.py diag --require-fresh --show-suppressed --dialect tcl8.6 --tcl-bin target/debug/tcl $(basename "$f")"
  python3 .claude/skills/tcl-probe/tcl_probe.py diag --require-fresh --show-suppressed --dialect tcl8.6 --tcl-bin target/debug/tcl "$f" 2>&1
  echo "exit $?"
  echo "\$ tcl_probe.py lsp --require-fresh --settle --server-bin target/debug/tcl-lsp-server diagnostics $(basename "$f")"
  python3 .claude/skills/tcl-probe/tcl_probe.py lsp --require-fresh --settle --server-bin target/debug/tcl-lsp-server diagnostics "$f" 2>&1
  echo "exit $?"
done

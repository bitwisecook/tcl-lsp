#!/usr/bin/env bash
# Second editor round (0-based LINE COL). Usage: editor2.sh BINROOT
R=${1:-/tmp/claude-0/s/252694261972/scratchpad/v3060/bin}
D=$(cd "$(dirname "$0")/../editor" && pwd)
C=/home/user/tcl-lsp/.claude/skills/lsp-client/lsp_client.py
for b in fixed base; do
  W=$(mktemp -d); cp $D/ed3.tcl $W/; f=ed3.tcl
  run() { echo "### $b $f $*"; python3 $C --server-bin $R/$b/tcl-lsp-server --server-dir $W "$@" 2>&1 | head -12 | cut -c1-150; }
  run hover $W/$f 5 29     # 'create' (line0 5: set e [::tcl::chan::events create ::E1])
  run hover $W/$f 6 4      # 'allow' ($e allow read)
  run hover $W/$f 8 5      # 'watch' ($h watch ch read), subclass instance
  run completion $W/$f 9 3   # '$h ' subclass instance
  run completion $W/$f 11 5  # '::hh '
  run completion $W/$f 13 3  # '$o '
  run hover $W/$f 10 3     # H create ::hh
  rm -rf $W
done

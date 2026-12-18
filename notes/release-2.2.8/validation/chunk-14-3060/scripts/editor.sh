#!/usr/bin/env bash
# Editor-feature probes. All LINE COL are 0-based (LSP). Usage: editor.sh BINROOT
R=${1:-/tmp/claude-0/s/252694261972/scratchpad/v3060/bin}
D=$(cd "$(dirname "$0")/../editor" && pwd)
C=/home/user/tcl-lsp/.claude/skills/lsp-client/lsp_client.py
for b in fixed base; do
  for f in ed.tcl ed2.tcl; do
    W=$(mktemp -d); cp $D/$f $W/
    run() { echo "### $b $f $*"; python3 $C --server-bin $R/$b/tcl-lsp-server --server-dir $W "$@" 2>&1 | head -${LIM:-25}; }
    if [ $f = ed.tcl ]; then
      run hover $W/$f 5 12      # ::tcl::chan::events in create call
      run hover $W/$f 5 32      # 'create'
      run hover $W/$f 6 4       # 'allow' on instance
      run hover $W/$f 8 4       # 'watch' via subclass instance
      run hover $W/$f 2 20      # superclass arg
      run completion $W/$f 9 18 # after '::tcl::chan::core '
      run completion $W/$f 10 3 # after '$e '
      run definition $W/$f 5 12
      run definition $W/$f 2 20
      run definition $W/$f 7 8
      run definition $W/$f 8 4
    else
      run hover $W/$f 1 12
      run hover $W/$f 2 5
      run definition $W/$f 1 12
      run definition $W/$f 6 6
      run definition $W/$f 6 4
      run hover $W/$f 6 4
      run hover $W/$f 7 4
    fi
    rm -rf $W
  done
done

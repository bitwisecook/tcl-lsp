#!/usr/bin/env bash
set -e
S=/tmp/claude-0/s/252694261972/scratchpad/v3060
for n in fixed base; do
  if [ $n = fixed ]; then sha=3c98db1e3a; else sha=$(git -C /home/user/tcl-lsp rev-parse 3c98db1e3a^1); fi
  [ -d $S/wt-$n ] || git -C /home/user/tcl-lsp worktree add $S/wt-$n $sha
  cp -r /home/user/rc/rust/.deps $S/wt-$n/rust/.deps
  ( cd $S/wt-$n && source /home/user/tcl-lsp/scripts/dev/agent-build-env.sh && cd rust && cargo build -q -p tcl-cli -p tcl-lsp-server ) 
  mkdir -p $S/bin/$n
  cp $S/wt-$n/target/debug/tcl $S/wt-$n/target/debug/tcl-lsp-server $S/bin/$n/
  echo "$n built $sha"; df -h / | tail -1
  rm -rf $S/wt-$n/target
done
echo DONE

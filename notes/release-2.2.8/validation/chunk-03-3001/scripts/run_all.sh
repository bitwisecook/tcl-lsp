#!/bin/bash
# usage: run_all.sh PROFILE LISTFILE [DIALECTS...]  -- fixed/base x dialects, 4 in parallel
cd "$(dirname "$0")/.."
P=${1:-full}; LIST=${2:-core.txt}; shift 2
DS=${@:-8.4 8.5 8.6 9.0 9.1}
for d in $DS; do for l in fixed base; do
  b=/home/user/rc/target/debug; [ $l = base ] && b=/home/user/rc4/target/debug
  echo "$l $b tcl$d $P $LIST"
done; done | xargs -P4 -L1 bash -c 'python3 scripts/run_opt.py $0 $1 $2 $3 40 $4'

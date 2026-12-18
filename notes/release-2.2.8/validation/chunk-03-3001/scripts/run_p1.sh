#!/bin/bash
cd "$(dirname "$0")/.."
export FX_DIR=part1/in RES_SUB=p1
for prof in full default readability standard aggressive; do for d in 8.4 8.5 8.6 9.0 9.1; do for l in fixed base; do
  b=/home/user/rc/target/debug; [ $l = base ] && b=/home/user/rc4/target/debug
  echo "$l $b tcl$d $prof"
done; done; done | xargs -P3 -L1 bash -c 'python3 scripts/run_opt.py $0 $1 $2 $3 56'

#!/bin/bash
# usage: corpus_cli.sh base|fixed ; runs tcl diag --json per corpus dir, records CPU times
K=/tmp/claude-0/s/252694261972/scratchpad/keep
cd $(dirname $0)/..
b=$1
mkdir -p raw/corpus
for sub in tcllib-claytool tcllib-control tcl86 tk86 tcl90 tk90; do
  case $sub in *90) d=tcl9.0;; *) d=tcl8.6;; esac
  { time timeout 900 $K/$b-3078/tcl diag --dialect $d --json fixtures/corpus/$sub > raw/corpus/$b-$sub.json 2> raw/corpus/$b-$sub.err ; echo "rc=$?" >> raw/corpus/$b-$sub.err; } 2> raw/corpus/$b-$sub.time
done

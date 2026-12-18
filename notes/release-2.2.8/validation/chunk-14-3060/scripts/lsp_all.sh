#!/usr/bin/env bash
cd "$(dirname "$0")/.."
R=/tmp/claude-0/s/252694261972/scratchpad/v3060/bin
for b in fixed base; do
  python3 scripts/lsp_run.py results/lsp-$b.json $R $b fixtures tcl8.6,tcl9.0 $(cat results/lsp-subset.txt | tr '\n' ' ')
done
python3 scripts/lsp_run.py results/part1-lsp-base.json $R base part1 tcl8.6,tcl9.0 repro forms2 c-noname c-norequire

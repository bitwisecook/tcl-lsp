#!/bin/bash
# usage: run_corpus2.sh BIN ITEMS...   item = tcllib | 8.4 | 8.5 | ...
D=/home/user/audit/notes/release-2.2.8/validation/chunk-14-2954
b=$1; shift
for it in "$@"; do
  if [ $it = tcllib ]; then CH=10 python3 $D/scripts/run_cli.py $b $D/corpus/tcllib corpus_tcllib 8.6
  else CH=5 python3 $D/scripts/run_cli.py $b $D/corpus/lib$it corpus_lib$it $it; fi
done

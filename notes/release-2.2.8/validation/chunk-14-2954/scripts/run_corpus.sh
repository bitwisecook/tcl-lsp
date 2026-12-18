#!/bin/bash
D=/home/user/audit/notes/release-2.2.8/validation/chunk-14-2954
for b in rc rc5; do
  CH=10 python3 $D/scripts/run_cli.py $b $D/corpus/tcllib corpus_tcllib 8.6
  for v in 8.4 8.5 8.6 9.0 9.1; do CH=5 python3 $D/scripts/run_cli.py $b $D/corpus/lib$v corpus_lib$v $v; done
done

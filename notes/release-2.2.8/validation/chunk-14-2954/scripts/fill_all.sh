#!/bin/bash
D=/home/user/audit/notes/release-2.2.8/validation/chunk-14-2954
b=$1
for v in 8.5 8.6 9.0 9.1; do python3 $D/scripts/fill_missing.py $b corpus_lib$v $v $D/corpus/lib$v; done

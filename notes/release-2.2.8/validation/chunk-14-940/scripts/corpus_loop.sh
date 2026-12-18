#!/bin/bash
cd /home/user/audit/notes/release-2.2.8/validation/chunk-14-940
for n in $(seq 1 30); do python3 scripts/run_corpus.py results/corpus.jsonl 600 >> results/corpus_run.log 2>&1; grep -q "remaining 0" results/corpus_run.log && break; done
echo finished >> results/corpus_run.log

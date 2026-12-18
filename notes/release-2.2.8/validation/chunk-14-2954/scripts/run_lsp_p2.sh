#!/bin/bash
D=/home/user/audit/notes/release-2.2.8/validation/chunk-14-2954
cd $D/fixtures/p2_lsp
for b in rc rc5; do ( time timeout 600 python3 $D/scripts/lsp_batch.py /home/user/$b tcl8.6 $D/raw/p2lsp_${b}_8.6.json $PWD/*.tcl ) 2> $D/raw/p2lsp_${b}_8.6.time; done

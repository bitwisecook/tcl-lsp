#!/bin/bash
# j.sh OUTDIR LABEL DIR CMD... : run one set in its own folder, keep the full output and the time
export PATH=/tmp/steward/bin:$PATH; o=/home/user/out/$1; l=$2; d=$3; shift 3; mkdir -p $o /tmp/steward/run/$d/t; cd /tmp/steward/run/$d || exit 1
s=$(date +%s); { echo "\$ (cd run/$d; $*)"; "$@" 2>&1; echo "[exit $?, $(( $(date +%s)-s )) s]"; } > $o/$l.txt; echo "== $l: $(tail -1 $o/$l.txt)"

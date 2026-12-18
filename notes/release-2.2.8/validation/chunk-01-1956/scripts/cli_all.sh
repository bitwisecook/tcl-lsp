#!/bin/bash
# usage: cli_all.sh BIN_LABEL DIALECT  -> raw/p2-cli-$label-$dialect.jsonl (one line per file: file, secs, json)
K=/tmp/claude-0/s/252694261972/scratchpad/keep
cd $(dirname $0)/..
b=$1; d=$2; out=raw/p2-cli-$b-$d.jsonl; : > $out
for f in $(cat raw/p2-files.txt); do
  s=$(date +%s.%N)
  j=$( { timeout 180 $K/$b-3078/tcl diag --dialect $d --json $f 2>/dev/null | sed 1d | tr -d '\n'; } )
  e=$(date +%s.%N)
  python3 - "$f" "$s" "$e" "$j" >> $out <<'PY'
import sys,json
f,s,e,j=sys.argv[1:5]
try: d=json.loads(j)[0]['diagnostics']
except Exception: d=None
print(json.dumps({'file':f,'secs':round(float(e)-float(s),2),'diags':d}))
PY
done

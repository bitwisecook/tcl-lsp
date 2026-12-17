#!/usr/bin/env bash
# usage: run_corpus.sh NAME TCLBIN ; W210 diagnostics over the real-code corpus (tcl8.6 dialect)
V=/home/user/audit/notes/release-2.2.8/validation/chunk-02-2954-2658
xargs -a $V/corpus-files.txt -n 100 $2 diag --dialect tcl8.6 --json 2>/dev/null | python3 -c "
import sys,json
txt=sys.stdin.read()
dec=json.JSONDecoder(); i=0; out=[]
while i < len(txt):
    while i < len(txt) and txt[i].isspace(): i+=1
    if i>=len(txt): break
    o,i=dec.raw_decode(txt,i); out+=o
res={e['file']:[(d['line'],d['column'],d['message']) for d in e['diagnostics'] if d['code']=='W210'] for e in out}
json.dump(res,open('$V/results/corpus-$1.json','w'),indent=0,sort_keys=True); print('$1',len(res),sum(len(v) for v in res.values()))
"

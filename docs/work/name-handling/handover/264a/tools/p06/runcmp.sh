#!/bin/bash
# usage: runcmp.sh TARGET FILTER OUT
cd /home/user/tcl-lsp
S=/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p06
TCL_REGISTRY_TEST_INSTALL= CARGO_INCREMENTAL=0 RUST_MIN_STACK=67108864 cargo test -p tcl-compiler-it --test $1 --no-fail-fast -- $2 > $S/$3 2>&1
python3 - $S/$3 <<'PY'
import re,sys
S='/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p06/'
base={}
for l in open(S+'tests.tsv'):
    p=l.rstrip('\n').split('\t'); base[p[0].split('::')[-1]]=p[4]
res={}
for l in open(sys.argv[1]):
    m=re.match(r'test (\S+) \.\.\. (ok|FAILED)',l)
    if m: res[m.group(1).split('::')[-1]]=m.group(2)
bad=[(n,r,base.get(n)) for n,r in res.items() if (r=='FAILED')!=(base.get(n)=='1')]
print(len(res),'ran;', sum(r=='FAILED' for r in res.values()),'failed; mismatches:',bad)
PY

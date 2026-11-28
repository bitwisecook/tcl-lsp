#!/bin/bash
cd /home/user/tcl-lsp
S=/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p07
TCL_REGISTRY_TEST_INSTALL= CARGO_INCREMENTAL=0 cargo check -p tcl-compiler --all-targets --message-format=json > $S/src.json 2> $S/src.err
echo done $? >> $S/src.err
python3 - <<'PY'
import json,collections
S='/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p07'
c=collections.Counter(); seen=set()
for l in open(S+'/src.json'):
    try: m=json.loads(l)
    except: continue
    if m.get('reason')!='compiler-message': continue
    m=m['message']
    if m['level'] not in ('error','warning'): continue
    sp=[s for s in m['spans'] if s['is_primary']]
    f=sp[0]['file_name'] if sp else '?'
    mine=('src/optimiser' in f or 'src/registry_invocation' in f)
    key=(m['level'],f,sp[0]['line_start'] if sp else 0,m['message'])
    if key in seen: continue
    seen.add(key)
    c[(m['level'],'mine' if mine else 'other')]+=1
    if mine: print(m['level'],f,key[2],m['message'][:120])
print(dict(c))
PY

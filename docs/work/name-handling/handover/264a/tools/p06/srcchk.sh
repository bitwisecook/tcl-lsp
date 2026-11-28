#!/bin/bash
cd /home/user/tcl-lsp
S=/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p06
TCL_REGISTRY_TEST_INSTALL= CARGO_INCREMENTAL=0 cargo check -p tcl-compiler --all-targets --message-format=json > $S/src.json 2>$S/src.err
echo "EXIT $?" >> $S/src.err
python3 - <<'PY' > $S/src.sum
import json,re
S='/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p06/'
for l in open(S+'src.json'):
    try: m=json.loads(l)
    except: continue
    if m.get('reason')!='compiler-message' or not m['message']['spans']: continue
    f=m['message']['spans'][0]['file_name']
    mine=re.match(r'rust/tcl-compiler/src/command_binding/[a-n]',f) or f.endswith('command_binding.rs')
    if mine or m['message']['level']=='error':
        print(m['message']['level'], f, m['message']['spans'][0]['line_start'], m['message']['message'][:110])
PY

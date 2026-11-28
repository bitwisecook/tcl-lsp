#!/bin/bash
cd /home/user/tcl-lsp
S=/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p05
TCL_REGISTRY_TEST_INSTALL= CARGO_INCREMENTAL=0 cargo check -p tcl-compiler --all-targets --message-format=json > $S/src.json 2>$S/src.err
echo "EXIT $?" >> $S/src.err
python3 -c "
import json
for l in open('$S/src.json'):
    try: m=json.loads(l)
    except: continue
    if m.get('reason')=='compiler-message' and m['message']['spans'] and ('command_binding' in m['message']['spans'][0]['file_name'] or m['message']['level']=='error'):
        print(m['message']['level'], m['message']['spans'][0]['file_name'], m['message']['message'][:100])
" > $S/src.sum

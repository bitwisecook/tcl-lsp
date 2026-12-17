#!/usr/bin/env bash
set -e -o pipefail
out=$(mkdir -p "$1" && cd "$1" && pwd -P)
probe=.claude/skills/tcl-probe/tcl_probe.py
family=/tmp/tcl02-3121-audit/notes/release-2.2.8/validation/chunk-02-2954-2658/fx2
corpus=/Users/jimd/src/tcl-lsp/tmp/tcllib-2.0/modules
python3 "$probe" diag --require-fresh --json --show-suppressed --code W210 --tcl-bin "$PWD/target/debug/tcl" --dialect tcl8.6 "$family"/*.tcl > "$out/family.json"
python3 "$probe" diag --require-fresh --json --show-suppressed --code W210 --tcl-bin "$PWD/target/debug/tcl" --dialect tcl8.6 "$corpus"/{coroutine/coro_auto,coroutine/coroutine,csv/csv,dns/ip,sasl/ntlm,practcl/build/class/project/library,stringprep/tools/gen_unicode_test}.tcl > "$out/tcllib-2.0.json"
python3 /tmp/tcl02-replay.py ordered_min "$out/min"
python3 - "$out" <<'PY'
import csv,json,re,sys
from pathlib import Path
out=Path(sys.argv[1])
family=json.loads((out/'family.json').read_text())
assert len(family['summary'])==477 and family['diagnostics']==[], family['diagnostics'][:10]
corpus=json.loads((out/'tcllib-2.0.json').read_text())
assert len(corpus['summary'])==7
expected={
    'coro_auto.tcl':(351,'s'),'coroutine.tcl':(417,'s'),'csv.tcl':(529,'start'),
    'ip.tcl':(527,'hex'),'ntlm.tcl':(356,'bin'),'library.tcl':(118,'header'),
    'gen_unicode_test.tcl':(115,'i'),
}
bad=[]
for row in corpus['diagnostics']:
    file=Path(row['file']).name
    line,name=expected[file]
    if row['line1']==line and row['message'].startswith(f"Variable '{name}' "):
        bad.append(row)
assert not bad,bad
def lsp_anchor(cli):
    return re.sub(r' (\d+):(\d+)(?=, |$)',lambda m:f' {int(m[1])-1}:{int(m[2])-1}',cli)
removed={
 'r01-idx-set-puts':'k','r01b-idx-incr-proc':'key','r01c-idx-lappend-host':'key',
 'r01d-idx-foreach-key':'key','r01e-idx-dq':'k','r01j-idx-v-both':'k','r01k-global-array':'key',
 'n02a-foreach-var-incr':'a','n02b-binaryscan-incr':'hex','n02c-regexp-set-self':'start',
 'n02d-foreach-toplevel':'i','n02e-scan-incr':'hex','n03-chan-event':'s',
}
must={
 'idx_before_write':'k 1:13','idx_same_command_write':'k 1:12','read_before_writer':'a 2:16',
 'regexp_after_branch':'start 2:67','regexp_other_missing':'other 3:27',
 'regexp_rebound_control':'start 6:27',
}
with (out/'min/product.tsv').open() as stream: rows=list(csv.DictReader(stream,delimiter='\t'))
assert len(rows)==len(list(Path('/tmp/tcl02-3121-min').glob('*.tcl')))*5
for r in rows:
    case,dialect,cli,supp,lsp=r.values()
    assert lsp_anchor(cli)==lsp,r
    if case in removed:
        assert not re.search(r'(?:^|, )'+re.escape(removed[case])+r' ',cli),r
    if case in must:
        assert cli==must[case],r
    if case=='channel_opaque_missing_control' and dialect in ('tcl8.6','tcl9.0','tcl9.1'):
        assert cli=='s 4:28',r
print(f'{len(rows)} exact/minimal CLI and LSP pairs, all 477 generated cases, and seven Tcllib warning sites passed')
PY

#!/usr/bin/env python3
"""Settled-LSP diagnostics for a fixture subset, batched per server session.
usage: run_lsp.py fixed|base LANGID BATCH_INDEX_OR_ALL   (positions: line0/col0 as sent by the server; we also store line1/col1)"""
import json, sys, pathlib, shutil, time, fnmatch
sys.path.insert(0, '/home/user/tcl-lsp/.claude/skills/tcl-probe')
sys.path.insert(0, '/home/user/tcl-lsp/.claude/skills/lsp-client')
import tcl_probe
tcl_probe.LspSession.diagnostics_for.__defaults__ = (300.0,)   # settle waits are long on a loaded host
which, langid = sys.argv[1], sys.argv[2]
sel = sys.argv[3] if len(sys.argv) > 3 else 'all'
ROOT = pathlib.Path(__file__).resolve().parent.parent
BIN = {'fixed': '/home/user/rc3/target/debug/tcl-lsp-server', 'base': '/home/user/rc2/target/debug/tcl-lsp-server'}[which]
import os
TAG = os.environ.get('LSP_TAG', '')
subset = json.load(open(ROOT / 'results' / f'lsp-subset{TAG}.json'))
BATCH = 20
batches = [subset[i:i + BATCH] for i in range(0, len(subset), BATCH)]
SCR = pathlib.Path('/tmp/claude-0/s/252694261972/scratchpad/lsp') / f'{which}-{langid}'
out_path = ROOT / 'results' / f'lsp{TAG}-{which}-{langid}.json'
out = json.load(open(out_path)) if out_path.exists() else {}
for bi, names in enumerate(batches):
    if sel != 'all' and int(sel) != bi: continue
    if all(n in out for n in names): continue
    d = SCR / f'b{bi}'
    shutil.rmtree(d, ignore_errors=True); d.mkdir(parents=True)
    for n in names:
        shutil.copy(ROOT / 'fixtures' / f'{n}.tcl', d / f'{n}.tcl')
    t0 = time.time()
    try:
        with tcl_probe.LspSession(d, pathlib.Path(BIN), scan_timeout=300) as s:
            uris = {n: s.open(d / f'{n}.tcl', langid) for n in names}
            for n, u in uris.items():
                t1 = time.time()
                try:
                    r = tcl_probe.op_diagnostics(s, u, settle=True)
                    out[n] = dict(ok=True, secs=round(time.time() - t1, 2),
                                  diags=[[x['line0'], x['col0'], x['code'], x['message'][:100] if str(x['code']).startswith(('T', 'IRULE')) else ''] for x in r['diagnostics']])
                except Exception as e:
                    out[n] = dict(ok=False, err=str(e)[:300], diags=[])
    except Exception as e:
        for n in names:
            out.setdefault(n, dict(ok=False, err=f'session: {str(e)[:300]}', diags=[]))
    json.dump(out, open(out_path, 'w'))
    print(which, langid, 'batch', bi, 'done', round(time.time() - t0, 1), 's', flush=True)

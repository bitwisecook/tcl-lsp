#!/usr/bin/env python3
"""Incremental-edit check: open a file, then didChange it through a sequence of versions and read the settled diagnostics after
each.  A stale per-cell fact would show as a T100 that does not follow the edit.  usage: lsp_edit.py fixed|base"""
import json, sys, pathlib, shutil, time
sys.path.insert(0, '/home/user/tcl-lsp/.claude/skills/tcl-probe'); sys.path.insert(0, '/home/user/tcl-lsp/.claude/skills/lsp-client')
import tcl_probe
which = sys.argv[1]
BIN = {'fixed': '/home/user/rc3/target/debug/tcl-lsp-server', 'base': '/home/user/rc2/target/debug/tcl-lsp-server'}[which]
ROOT = pathlib.Path(__file__).resolve().parent.parent
d = pathlib.Path('/tmp/claude-0/s/252694261972/scratchpad/lspedit') / which
shutil.rmtree(d, ignore_errors=True); d.mkdir(parents=True)
HEAD = 'proc p {} {\n    set x {puts clean}\n    upvar 0 x y\n'
V = [
 ('v1 clean write through alias (expect no T100)',  HEAD + '    set y {puts clean}\n    eval $x\n}\np\n', False),
 ('v2 tainted write through alias (expect T100)',   HEAD + '    set y [gets stdin]\n    eval $x\n}\np\n', True),
 ('v3 read moved before the write (expect none)',   HEAD + '    eval $x\n    set y [gets stdin]\n}\np\n', False),
 ('v4 alias now targets another cell (expect none)', HEAD.replace('upvar 0 x y', 'upvar 0 z y') + '    set y [gets stdin]\n    eval $x\n}\np\n', False),
 ('v5 alias back to x (expect T100)',               HEAD + '    set y [gets stdin]\n    eval $x\n}\np\n', True),
 ('v6 link line deleted (expect none: y is a plain local)', 'proc p {} {\n    set x {puts clean}\n    set y [gets stdin]\n    eval $x\n}\np\n', False),
 ('v7 global form (expect T100)', 'proc p {} {\n    global g\n    set g {puts clean}\n    set ::g [gets stdin]\n    eval $g\n}\np\n', True),
 ('v8 global line removed (expect none)', 'proc p {} {\n    set g {puts clean}\n    set ::g [gets stdin]\n    eval $g\n}\np\n', False),
]
f = d / 'edit.tcl'; f.write_text(V[0][1])
res = []
tcl_probe.LspSession.diagnostics_for.__defaults__ = (300.0,)
with tcl_probe.LspSession(d, pathlib.Path(BIN), scan_timeout=300) as s:
    uri = s.open(f, 'tcl8.6')
    for i, (label, text, expect) in enumerate(V):
        if i:
            s.client.send_notification('textDocument/didChange', {'textDocument': {'uri': uri, 'version': i + 1}, 'contentChanges': [{'text': text}]})
            s.texts[uri] = text
        time.sleep(0.5)
        r = tcl_probe.op_diagnostics(s, uri, settle=True) if i == 0 else None
        if r is None:
            # settled mode keys off pending didOpen only; wait for a quiet period then read the latest publication for this version
            t0 = time.time(); last = None
            while time.time() - t0 < 120:
                pubs = [p for p in s.client.diagnostic_publications(uri)]
                if pubs and pubs[-1].get('version') == i + 1: last = pubs[-1]
                if last is not None and time.time() - t0 > 3: break
                time.sleep(0.3)
            params = s.client.diagnostic_publications(uri)[-1] if last is None else last
            rows = [(x['range']['start']['line'], x['range']['start']['character'], x['code']) for x in params['diagnostics'] if x['code'] == 'T100']
            ver = params.get('version')
        else:
            rows = [(x['line0'], x['col0'], x['code']) for x in r['diagnostics'] if x['code'] == 'T100']; ver = r['version']
        res.append(dict(step=label, version=ver, t100_line0_col0=rows, expect=expect, ok=(bool(rows) == expect)))
        print(which, label, 'doc_version', ver, 'T100 (0-based line,col):', rows, 'OK' if bool(rows) == expect else 'MISMATCH', flush=True)
json.dump(res, open(ROOT / 'results' / f'lsp-edit-{which}.json', 'w'), indent=1)

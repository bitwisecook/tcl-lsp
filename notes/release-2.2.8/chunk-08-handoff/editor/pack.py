"""Rename and references with a reference inside a plain pack Body argument."""
import sys, json, pathlib, tempfile, subprocess, threading, queue, time
srv = sys.argv[1]
PACK = "speclib mylib 1.0 {\n    command custom {\n        arity 1\n        arg 0 -role Body\n    }\n}\n"
A = "namespace eval ::pkg { variable version 1; proc helper {} {} }\n"; B = "custom {puts $::pkg::version; ::pkg::helper}\n"
exec(open('/tmp/claude-0/s/409314351984/scratchpad/p/renp.py').read().split('class C:')[1].join(['class C:', '']).split('def one(')[0])
for opened in (True, False):
    with tempfile.TemporaryDirectory() as t:
        t = pathlib.Path(t).resolve(); (t/'.tcl-lsp').mkdir(); (t/'.tcl-lsp/mylib.tclspec').write_text(PACK); (t/'a.tcl').write_text(A); (t/'b.tcl').write_text(B)
        c = C(); c.req('initialize', {'processId': None, 'rootUri': t.as_uri(), 'workspaceFolders': [{'uri': t.as_uri(), 'name': 'w'}], 'capabilities': {}, 'initializationOptions': {}}); c.w({'method': 'initialized', 'params': {}})
        time.sleep(3)
        for n, x in (('a.tcl', A), ('b.tcl', B))[:2 if opened else 1]: c.w({'method': 'textDocument/didOpen', 'params': {'textDocument': {'uri': (t/n).as_uri(), 'languageId': 'tcl', 'version': 1, 'text': x}}})
        time.sleep(4)
        for what in ('version', 'helper'):
            pos = {'textDocument': {'uri': (t/'a.tcl').as_uri()}, 'position': {'line': 0, 'character': A.index(what) + 2}}
            r = c.req('textDocument/rename', {**pos, 'newName': 'fresh'}); q = c.req('textDocument/references', {**pos, 'context': {'includeDeclaration': True}})
            f = lambda ks: sorted(k.rsplit('/', 1)[1] for k in ks)
            print('b open' if opened else 'b on disk', what, 'rename:', f(((r.get('result') or {}).get('changes') or {})) or r.get('error'), 'references:', f([l['uri'] for l in q.get('result') or []]))
        c.p.kill()

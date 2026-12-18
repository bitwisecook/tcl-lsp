#!/usr/bin/env python3
"""usage: lspq_batch.py BIN OUT.jsonl FILE... ; one server per 40 files, empty workspace root."""
import sys, os, json, time, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import lspq, lsp_client as L
binp, out = sys.argv[1], sys.argv[2]; files = sys.argv[3:]
done = set()
if os.path.exists(out):
    for l in open(out): done.add(json.loads(l)['file'])
files = [f for f in files if f not in done]
root = lspq.mkroot()  # files carry a '# tcl-dialect:' directive
i = 0
with open(out, 'a') as fo:
    while i < len(files):
        chunk = files[i:i+40]; i += 40
        c = L.LspClient(root, [binp]); c.start()
        try:
            L.initialize(c); lspq.configure(c)
            try: c.wait_for_workspace_scan(60)
            except Exception as e: pass
            for f in chunk:
                try: r = lspq.process(c, f, True, 30)
                except Exception as e: r = {'error': str(e)}
                r['file'] = f
                fo.write(json.dumps(r) + '\n'); fo.flush()
        finally:
            try: c.process.kill()
            except Exception: pass

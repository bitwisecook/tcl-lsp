#!/usr/bin/env python3
"""usage: lspq_fresh.py BIN OUT.jsonl WORKERS FILE... ; a fresh server (empty workspace root) per file; resumable."""
import sys, os, json, time, concurrent.futures as cf
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import lspq, lsp_client as L
binp, out, W = sys.argv[1], sys.argv[2], int(sys.argv[3]); files = sys.argv[4:]
done = set()
if os.path.exists(out):
    for l in open(out): done.add(json.loads(l)['file'])
files = [f for f in files if f not in done]
def one(f):
    root = lspq.mkroot()
    c = L.LspClient(root, [binp]); c.start()
    t0 = time.time()
    try:
        L.initialize(c)
        try: c.wait_for_workspace_scan(60)
        except Exception: pass
        r = lspq.process(c, f, True, 60)
    except Exception as e:
        r = {'error': str(e)}
    finally:
        try: c.process.kill()
        except Exception: pass
        try: os.rmdir(root)
        except Exception: pass
    r['file'] = f; r['total'] = round(time.time() - t0, 2)
    return r
with open(out, 'a') as fo, cf.ThreadPoolExecutor(W) as ex:
    for r in ex.map(one, files):
        fo.write(json.dumps(r) + '\n'); fo.flush()

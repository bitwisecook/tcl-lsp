"""Rename immediately after didOpen, repeatedly. usage: ren.py SERVER RUNS"""
import sys, json, collections, pathlib, tempfile, subprocess, threading, queue, time
srv, runs = sys.argv[1], int(sys.argv[2])
A = pathlib.Path('/tmp/claude-0/s/409314351984/scratchpad/procren')
class C:
    def __init__(s):
        s.p = subprocess.Popen([srv], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL); s.q = queue.Queue(); s.n = 0
        threading.Thread(target=s.rd, daemon=True).start()
    def rd(s):
        while True:
            n = 0
            while (l := s.p.stdout.readline()) not in (b'\r\n', b''):
                if l.lower().startswith(b'content-length'): n = int(l.split(b':')[1])
            if not n: return
            m = json.loads(s.p.stdout.read(n))
            if 'method' in m and 'id' in m: s.w({'id': m['id'], 'result': [None] * len(m['params']['items']) if m['method'] == 'workspace/configuration' else None})
            elif 'id' in m: s.q.put(m)
    def w(s, m): b = json.dumps({'jsonrpc': '2.0', **m}).encode(); s.p.stdin.write(b'Content-Length: %d\r\n\r\n' % len(b) + b); s.p.stdin.flush()
    def req(s, meth, p):
        s.n += 1; i = s.n; s.w({'id': i, 'method': meth, 'params': p}); m = s.q.get(timeout=60); assert m['id'] == i; return m
def one(d, src, needle, off, disk_only):
    with tempfile.TemporaryDirectory() as t:
        t = pathlib.Path(t).resolve(); fs = {f.name: f.read_text() for f in sorted((A/d).glob('*.tcl'))}
        for k, v in fs.items(): (t/k).write_text(v)
        c = C(); c.req('initialize', {'processId': None, 'rootUri': t.as_uri(), 'workspaceFolders': [{'uri': t.as_uri(), 'name': 'w'}], 'capabilities': {}})
        c.w({'method': 'initialized', 'params': {}})
        for k in ([src] if disk_only else sorted(fs, reverse=(src == 'a.tcl'))):
            c.w({'method': 'textDocument/didOpen', 'params': {'textDocument': {'uri': (t/k).as_uri(), 'languageId': 'tcl', 'version': 1, 'text': fs[k]}}})
        at = fs[src].index(needle) + off; line = fs[src].count('\n', 0, at); col = at - fs[src].rfind('\n', 0, at) - 1
        r = c.req('textDocument/rename', {'textDocument': {'uri': (t/src).as_uri()}, 'position': {'line': line, 'character': col}, 'newName': 'fresh'})
        c.p.kill()
        if 'error' in r: return 'refused: ' + r['error']['message'].replace(t.as_uri(), '')[:75]
        ch = (r['result'] or {}).get('changes', {})
        return 'edits: ' + ' '.join(f"{k.rsplit('/',1)[1]}={len(v)}" for k, v in sorted(ch.items()))

def edited(d, src, needle, off, peer, pre):
    """Settle, insert text above the peer's references, rename at once; every edit must land on the old name."""
    with tempfile.TemporaryDirectory() as t:
        t = pathlib.Path(t).resolve(); fs = {f.name: f.read_text() for f in sorted((A/d).glob('*.tcl'))}
        for k, v in fs.items(): (t/k).write_text(v)
        c = C(); c.req('initialize', {'processId': None, 'rootUri': t.as_uri(), 'workspaceFolders': [{'uri': t.as_uri(), 'name': 'w'}], 'capabilities': {}})
        c.w({'method': 'initialized', 'params': {}})
        for k in fs: c.w({'method': 'textDocument/didOpen', 'params': {'textDocument': {'uri': (t/k).as_uri(), 'languageId': 'tcl', 'version': 1, 'text': fs[k]}}})
        time.sleep(3); fs[peer] = pre + fs[peer]
        c.w({'method': 'textDocument/didChange', 'params': {'textDocument': {'uri': (t/peer).as_uri(), 'version': 2}, 'contentChanges': [{'text': fs[peer]}]}})
        at = fs[src].index(needle) + off; line = fs[src].count('\n', 0, at); col = at - fs[src].rfind('\n', 0, at) - 1
        r = c.req('textDocument/rename', {'textDocument': {'uri': (t/src).as_uri()}, 'position': {'line': line, 'character': col}, 'newName': 'fresh'}); c.p.kill()
        if 'error' in r: return 'refused: ' + r['error']['message'][:75]
        out = []
        for k, v in sorted((r['result'] or {}).get('changes', {}).items()):
            ls = fs[k.rsplit('/', 1)[1]].split('\n')
            for e in v:
                a, b = e['range']['start'], e['range']['end']
                w = ls[a['line']][a['character']:b['character']] if a['line'] == b['line'] < len(ls) else '?'
                out.append(f"{k.rsplit('/', 1)[1]}:{w!r}")
        return ' '.join(sorted(out))
cases = (('proc','a.tcl','helper',2),('proc','b.tcl','helper',2),('class','a.tcl','Widget',2),('class','b.tcl','Widget',2),('method','a.tcl','draw',2),('method','b.tcl','draw',2))
for d, src, needle, off in cases:
    for disk in (False, True):
        print(d, src, 'peer on disk' if disk else 'both open', dict(collections.Counter(one(d, src, needle, off, disk) for _ in range(runs))), flush=True)
for d, src, needle, off in cases:
    peer = 'b.tcl' if src == 'a.tcl' else 'a.tcl'
    print(d, src, 'peer edited', dict(collections.Counter(edited(d, src, needle, off, peer, 'set zz 1\n') for _ in range(max(1, runs // 3)))), flush=True)

#!/usr/bin/env python3
"""tk.py enable FILE [name...] | rm FILE name... | list FILE"""
import re, sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from rs import items
D = '/home/user/tcl-lsp/rust/tcl-compiler-it/tests/it_5/unit_p04/'
cmd, f, *names = sys.argv[1:]
p = D + f
txt = open(p).read()
MARK = re.compile(r'[ \t]*#\[cfg\(any\(\)\)\] // P04-TODO[^\n]*\n')

def fn_chunks(txt):
    out = []
    def walk(a, b):
        for (x, y) in items(txt, a, b):
            t = txt[x:y]
            mm = re.search(r'^\s*(?:(?:\s*//[^\n]*\n)|(?:\s*#\[[^\n]*\]\n))*\s*(?:pub\s+)?mod\s+(\w+)\s*\{', t)
            if mm and '#[test]' not in t[:mm.end()]:
                ob = x + t.index('{', mm.start(1)); cb = y - 1 - (len(t) - len(t.rstrip()))
                walk(ob + 1, cb)
                continue
            m = re.search(r'\bfn\s+(\w+)', t)
            out.append((x, y, m.group(1) if m else None))
    walk(0, len(txt))
    return out

if cmd == 'list':
    for x, y, n in fn_chunks(txt):
        if MARK.search(txt[x:y]): print(n)
elif cmd in ('enable', 'rm'):
    chunks = fn_chunks(txt)
    sel = [(x, y, n) for (x, y, n) in chunks if (not names and cmd == 'enable' and MARK.search(txt[x:y])) or n in names]
    miss = [n for n in names if n not in [c[2] for c in sel]]
    if miss: print('MISSING', miss)
    for x, y, n in sorted(sel, reverse=True):
        if cmd == 'rm':
            txt = txt[:x] + txt[y:]
        else:
            seg = MARK.sub('', txt[x:y])
            txt = txt[:x] + seg + txt[y:]
    open(p, 'w').write(txt)
    print(cmd, len(sel))

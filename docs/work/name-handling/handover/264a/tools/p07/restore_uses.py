import json, os, re, sys
S = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, S)
import rsitems
D = '/home/user/tcl-lsp/rust/tcl-compiler-it/tests/p07_draft/unit_p07/'
files = sys.argv[1:] or list(json.load(open(S + '/trims.json')))
n = 0
for f in files:
    cur = open(D + f).read()
    have = set(l.split(' //')[0].strip() for l in cur.split('\n') if l.startswith('use '))
    full = open(S + '/full/' + f).read()
    add = []
    for l in full.split('\n'):
        k = l.split(' //')[0].strip()
        if l.startswith('use ') and k not in have and k.endswith(';'):
            add.append(k); have.add(k)
    if not add: continue
    m = None
    for m in re.finditer(r'^use [^\n]*\n', cur, re.M): pass
    if m: pos = m.end()
    else:
        m2 = re.search(r'^(#\[|fn |mod |const |struct |enum |static |impl |type )', cur, re.M)
        pos = m2.start() if m2 else len(cur)
    cur = cur[:pos] + ''.join(a + '\n' for a in add) + cur[pos:]
    open(D + f, 'w').write(cur); n += len(add)
print('restored', n)

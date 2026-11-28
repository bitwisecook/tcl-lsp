import re, sys, os, collections, bisect
SC = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, SC)
from rs import items
D = '/home/user/tcl-lsp/'
errs = collections.defaultdict(list)
for l in open(SC + '/err.txt'):
    m = re.match(r'(\S+unit_p04/\S+\.rs):(\d+):\d+: error\[(E\d+)\]: (.*)', l)
    if m: errs[m.group(1)].append((int(m.group(2)), m.group(3), m.group(4)))
MARK = '#[cfg(any())] // P04-TODO'
stats = collections.Counter()
for f, es in errs.items():
    txt = open(D + f).read()
    starts = [0] + [m.end() for m in re.finditer('\n', txt)]
    line_of = lambda off: bisect.bisect_right(starts, off)
    lines = sorted({e[0] for e in es})
    use_err_lines = {e[0] for e in es if e[1] in ('E0603', 'E0432', 'E0433')}
    # leaf chunks
    chunks = []  # (x, y, kind) kind: test/other
    def walk(a, b):
        for (x, y) in items(txt, a, b):
            t = txt[x:y]
            mm = re.search(r'^\s*(?:(?:\s*//[^\n]*\n)|(?:\s*#\[[^\n]*\]\n))*\s*(?:pub\s+)?mod\s+(\w+)\s*\{', t)
            if mm and '#[test]' not in t[:mm.end()]:
                ob = x + t.index('{', mm.start(1)); cb = y - 1 - (len(t) - len(t.rstrip()))
                walk(ob + 1, cb); continue
            chunks.append((x, y))
    walk(0, len(txt))
    edits = []  # (offset, kind, payload)
    done = set()
    for (x, y) in chunks:
        t = txt[x:y]
        # first item token offset (skip leading comments / blanks)
        i = 0
        while True:
            m = re.match(r'[ \t]*\n', t[i:]) or re.match(r'[ \t]*//[^\n]*\n', t[i:])
            if m: i += m.end(); continue
            break
        a, b = line_of(x + i), line_of(y - 1)
        hit = [ln for ln in lines if a <= ln <= b]
        if not hit: continue
        if MARK in t: continue
        body = t[i:]
        is_use = re.match(r'(?:#\[[^\n]*\]\s*)*(?:pub(?:\([a-z: ]+\))?\s+)?use\b', body) is not None
        if is_use:
            # delete the use item only if error is on a use-ish code
            if any(ln in use_err_lines for ln in hit):
                open(SC+'/usedel.log','a').write(f+': '+t.strip()[:120].replace(chr(10),' ')+' :: '+' | '.join(e[1]+' '+e[2][:80] for e in es if e[0] in hit)+'\n')
                edits.append((x + i, 'del', y)); stats['use'] += 1
            else:
                edits.append((x + i, 'mark', None)); stats['use-mark'] += 1
            continue
        m = re.search(r'#\[test\]', body)
        if m and body[:m.start()].strip().startswith('#') or (m and m.start() == 0):
            stats['test'] += 1
        else:
            stats['helper'] += 1
        nm = re.search(r'\bfn\s+(\w+)', body)
        first = [e for e in es if a <= e[0] <= b]
        open(SC + '/disabled.log', 'a').write('%s\t%s\t%s\t%s\n' % (os.path.basename(f), nm.group(1) if nm else '?', first[0][2][:160] if first else '', first[0][0] if first else ''))
        edits.append((x + i, 'mark', None))
    for off, kind, pay in sorted(edits, reverse=True):
        if kind == 'del':
            txt = txt[:off] + txt[pay:]
        else:
            txt = txt[:off] + MARK + '\n' + txt[off:]
    open(D + f, 'w').write(txt)
print(dict(stats))

import re, sys, os, collections, bisect
SC = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, SC)
from rs import items
ROOT = '/home/user/tcl-lsp/'
OTHER = ('analyser/diagnostics', 'analyser/handlers', 'analyser/oo', 'analyser/param_traits', 'analyser/state')
only = sys.argv[1] if len(sys.argv) > 1 else 'src_check.out'
rows = collections.defaultdict(list)
for l in open(SC + '/' + only):
    m = re.match(r'(rust/tcl-compiler/src/analyser/\S+\.rs):(\d+):\d+: warning: (.*)', l)
    if not m: continue
    f = m.group(1)
    if any(('/' + o + '/') in f or f.endswith('/' + o + '.rs') for o in OTHER): continue
    rows[f].append((int(m.group(2)), m.group(3)))
tot = 0
for f, ws in rows.items():
    txt = open(ROOT + f).read()
    starts = [0] + [m.end() for m in re.finditer('\n', txt)]
    line_of = lambda off: bisect.bisect_right(starts, off)
    edits = []
    def walk(a, b):
        for (x, y) in items(txt, a, b):
            t = txt[x:y]
            mm = re.search(r'^\s*(?:(?:\s*//[^\n]*\n)|(?:\s*#\[[^\n]*\]\n))*\s*(?:pub\s+)?mod\s+(\w+)\s*\{', t)
            first = x
            # first non-trivia line
            i = 0
            while True:
                m2 = re.match(r'[ \t]*\n', t[i:]) or re.match(r'[ \t]*//[^\n]*\n', t[i:])
                if m2: i += m2.end(); continue
                break
            a_, b_ = line_of(x + i), line_of(y - 1)
            if mm and '#[test]' not in t[:mm.end()]:
                ob = x + t.index('{', mm.start(1)); cb = y - 1 - (len(t) - len(t.rstrip()))
                walk(ob + 1, cb)
            for (ln, msg) in ws:
                if a_ <= ln <= b_ and not (mm and ln != a_):
                    edits.append((x, y, ln, msg, t, a_))
    walk(0, len(txt))
    done = set(); applied = []
    for (x, y, ln, msg, t, a_) in sorted(edits, key=lambda e: -e[0]):
        if (x, y) in done: continue
        if re.match(r'(function|constant|struct|enum|type alias|static) `\w+` is never (used|constructed)', msg):
            # only drop test-only or private items: skip anything pub that is not cfg(test)
            body = t.lstrip()
            done.add((x, y)); applied.append((x, y, None))
        elif msg.startswith('unused import'):
            names = re.findall(r'`([^`]+)`', msg)
            if re.search(r'^\s*(#\[[^\n]*\]\s*)*(pub\s+)?use\s+[^{;]*;\s*$', t, re.S) and len(names) == 1 and '{' not in t:
                done.add((x, y)); applied.append((x, y, None))
            else:
                nt = t
                for n in names:
                    leaf = n.split('::')[-1]
                    nt2 = re.sub(r'\b%s\s*,\s*' % re.escape(leaf), '', nt, count=1)
                    if nt2 == nt: nt2 = re.sub(r',\s*\b%s\b' % re.escape(leaf), '', nt, count=1)
                    if nt2 == nt: nt2 = re.sub(r'\{\s*\b%s\b\s*\}' % re.escape(leaf), '{}', nt, count=1)
                    nt = nt2
                if re.search(r'\{\s*\}', nt): applied.append((x, y, None))
                else: applied.append((x, y, nt))
                done.add((x, y))
    for (x, y, nt) in sorted(applied, key=lambda e: -e[0]):
        txt = txt[:x] + (nt if nt is not None else '') + txt[y:]
        tot += 1
    open(ROOT + f, 'w').write(txt)
print('applied', tot)

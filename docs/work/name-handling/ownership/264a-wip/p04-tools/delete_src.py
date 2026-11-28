import re, sys, os
SC = os.path.dirname(os.path.abspath(__file__))
src = open(SC + '/gen.py').read()
src = src.split("changed = True")[0]   # definitions only (no generation)
exec(compile(src, 'gen_defs', 'exec'))
dry = '--dry' in sys.argv
HOLD = {l.strip() for l in open(SC + '/hold.txt').read().splitlines() if l.strip()} if os.path.exists(SC + '/hold.txt') else set()
DELETED = {l.split('\t')[0] for l in open(SC + '/del_reasons.tsv').read().splitlines() if l.strip()}

def dest_enabled(f):
    """Set of enabled test fn names in the dest file(s) for src file f."""
    mp = modpath(f)
    parent_in_dest = False
    pf = '/'.join(f.split('/')[:-1]) + '.rs'
    if is_test_only(f) and os.path.exists(SRC + pf) and is_test_only(pf):
        dpath = flat_name(pf) + '/' + f.split('/')[-1]
    else:
        dpath = flat_name(f) + '.rs'
    p = DEST + dpath
    if not os.path.exists(p): return set()
    t = open(p).read()
    names = set()
    for m in re.finditer(r'((?:#\[[^\n]*\]\s*(?://[^\n]*\n\s*)?)*)#\[test\]((?:\s*#\[[^\n]*\])*)\s*(?:pub\s+)?fn\s+(\w+)', t):
        pre = m.group(1)
        if 'cfg(any())' in pre: continue
        names.add(m.group(3))
    # also catch `#[cfg(any())] // P04-TODO\n#[test]`
    for m in re.finditer(r'#\[cfg\(any\(\)\)\][^\n]*\n\s*#\[test\](?:\s*#\[[^\n]*\])*\s*fn\s+(\w+)', t):
        names.discard(m.group(1))
    return names

total_removed = 0
removed_names = []
for f in files:
    if f not in S.values(): continue
    if not os.path.exists(SRC + f): continue
    text = open(SRC + f).read()
    mp = modpath(f)
    ents = parse_region(text, 0, len(text), mp, None)
    en = dest_enabled(f)
    if en is None: continue
    # gather ranges to delete (need absolute offsets -> reparse with offsets)
    dels = []
    def walk(a, b, path):
        for (x, y) in items(text, a, b):
            t = text[x:y]
            attrs, rest = chunk_info(t)
            if any(re.fullmatch(r'#\[test\]', a_) for a_ in attrs):
                name = re.match(r'(?:pub(?:\([a-z]+\))?\s+)?fn\s+(\w+)', rest).group(1)
                full = '::'.join(path + [name])
                if full in S and full not in HOLD and (name in en or full in DELETED):
                    dels.append((x, y, full))
                continue
            m = re.match(r'(?:pub(?:\([a-z]+\))?\s+)?mod\s+(\w+)\s*\{', rest)
            if m:
                ob = x + t.index('{', t.index('mod ' + m.group(1)))
                cb = y - 1 - (len(t) - len(t.rstrip()))
                walk(ob + 1, cb, path + [m.group(1)])
    walk(0, len(text), mp)
    if not dels: continue
    new = text
    for (x, y, full) in sorted(dels, reverse=True):
        new = new[:x] + new[y:]
        removed_names.append(full)
    # does any test remain in a region? check each cfg(test) region
    if not dry:
        open(SRC + f, 'w').write(new)
    total_removed += len(dels)
print('removed', total_removed)
open(SC + '/removed.txt', 'w').write('\n'.join(removed_names))

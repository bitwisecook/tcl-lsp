import re, sys, os
SC = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, SC)
src = open(SC + '/gen.py').read().split("changed = True")[0]
exec(compile(src, 'gen_defs', 'exec'))
dry = '--dry' in sys.argv
allf = sorted(set(S.values()) | {'analyser/scope/tests.rs'})
removed_files = []
def decl_remove(parent, name):
    p = SRC + parent
    t = open(p).read()
    pat = re.compile(r'(?:[ \t]*#\[(?:cfg\(test\)|path[^\]]*)\]\n)*[ \t]*(?:pub(?:\([a-z]+\))? )?mod ' + re.escape(name) + r';\n')
    n = pat.subn('', t)
    if n[1] != 1: print('WARN decl', parent, name, n[1]); return
    if not dry: open(p, 'w').write(n[0])
# children first (deepest paths first)
for f in sorted(allf, key=lambda x: -x.count('/')):
    if not os.path.exists(SRC + f): continue
    t = open(SRC + f).read()
    if is_test_only(f):
        if '#[test]' in t: continue
        # children files still existing?
        kids = [m for m in re.findall(r'^\s*(?:pub )?mod (\w+);', t, re.M)]
        pdir = f[:-3]
        if any(os.path.exists(SRC + pdir + '/' + k + '.rs') for k in kids): continue
        parent = '/'.join(f.split('/')[:-1])
        pf = parent + '.rs' if os.path.exists(SRC + parent + '.rs') else parent + '/mod.rs'
        name = f.split('/')[-1][:-3]
        decl_remove(pf, name)
        if not dry: os.remove(SRC + f)
        removed_files.append(f)
        # empty dir cleanup
        d = os.path.dirname(SRC + f)
        if not dry and os.path.isdir(d) and not os.listdir(d): os.rmdir(d)
    else:
        # inline cfg(test) mods with no #[test]
        ents = parse_region(t, 0, len(t), modpath(f), None)
        dels = []
        def walk(a, b):
            for (x, y) in items(t, a, b):
                ch = t[x:y]
                attrs, rest = chunk_info(ch)
                m = re.match(r'(?:pub(?:\([a-z]+\))?\s+)?mod\s+(\w+)\s*\{', rest)
                if m and any('cfg(test)' in a_ for a_ in attrs) and '#[test]' not in ch:
                    dels.append((x, y))
        walk(0, len(t))
        if dels and not dry:
            for x, y in sorted(dels, reverse=True): t = t[:x] + t[y:]
            open(SRC + f, 'w').write(t)
        if dels: removed_files.append(f + ' (inline mod x%d)' % len(dels))
print('\n'.join(removed_files))

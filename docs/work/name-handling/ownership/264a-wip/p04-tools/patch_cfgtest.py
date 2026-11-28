import sys, re, os
SC = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, SC)
src = open(SC + '/gen.py').read().split("changed = True")[0]
exec(compile(src, 'g', 'exec'))

def parent_cfgtest_uses(ppath):
    for cand in ('/'.join(ppath) + '.rs', '/'.join(ppath) + '/mod.rs'):
        if os.path.exists(SRC + cand):
            txt = open(SRC + cand).read(); break
    else: return []
    out = []
    for (x, y) in items(txt, 0, len(txt)):
        t = txt[x:y]
        attrs, rest = chunk_info(t)
        if not re.match(r'(?:pub(?:\([a-z: ]+\))?\s+)?use\s', rest): continue
        if not any(a_ == '#[cfg(test)]' for a_ in attrs): continue
        for path, name in expand_use(rest):
            first = path.split('::')[0]
            path = re.sub(r'^self::', '::'.join(ppath) + '::', path)
            if path.startswith('super') or path.startswith('crate'):
                path = fix_paths(path + '::', ppath, False)[:-2]
            elif first in child_names(ppath, txt) and not first.startswith('tcl_'):
                path = 'tcl_compiler::' + '::'.join(ppath) + '::' + path
            out.append((path, name))
    return out

files_all = sorted(set(S.values()) | {'analyser/scope/tests.rs'})
for f in files_all:
    mp = modpath(f)
    tonly = is_test_only(f)
    par = mp[:-1] if tonly else mp
    # dest path
    pf = '/'.join(f.split('/')[:-1]) + '.rs'
    if tonly and os.path.exists(SRC + pf) and is_test_only(pf):
        continue  # child: uses super::* of the dest parent
    p = DEST + flat_name(f) + '.rs'
    if not os.path.exists(p): continue
    t = open(p).read()
    glob = 'use tcl_compiler::%s::*;' % '::'.join(par)
    if glob not in t: continue
    add = []
    for path, name in parent_cfgtest_uses(par):
        if name == '*': continue
        if re.search(r'\buse [^;]*\b%s\b' % re.escape(name), t): continue
        body = t.split(glob, 1)[1]
        if not re.search(r'(?<![\w])%s(?![\w])' % re.escape(name), body): continue
        alias = '' if path.split('::')[-1] == name else ' as ' + name
        add.append('use %s%s;\n' % (path, alias))
    if add:
        t = t.replace(glob, glob + '\n' + ''.join(add), 1)
        open(p, 'w').write(t)
        print(os.path.basename(p), len(add))

SC_FRESH='/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p04/fresh/'
import re, sys, os, json
sys.path.insert(0, os.path.dirname(__file__))
from rs import items

ROOT = '/home/user/tcl-lsp'
SRC = ROOT + '/rust/tcl-compiler/src/'
DEST = SC_FRESH
TSV = ROOT + '/docs/work/name-handling/ownership/registry-test-moves-compiler-tests.tsv'
LIB = open(SRC + 'lib.rs').read()
TOP = set(re.findall(r'^\s*(?:pub(?:\([a-z]+\))?\s+)?mod\s+(\w+);', LIB, re.M))

TOP.add('naming')
S = {}
for line in open(TSV).read().splitlines()[3:]:
    t, pkg, f, *_ = line.split('\t')
    if pkg == 'P04': S[t] = f
files = sorted(set(S.values()))

def modpath(f):
    p = f[:-3].split('/')
    if p[-1] == 'mod': p = p[:-1]
    return p

def is_test_only(f):
    p = f.split('/')
    stem = p[-1][:-3]
    parent_dir = '/'.join(p[:-1])
    cands = [parent_dir + '.rs', parent_dir + '/mod.rs']
    for c in cands:
        if os.path.exists(SRC + c):
            txt = open(SRC + c).read()
            m = re.search(r'((?:^[ \t]*#\[[^\n]*\]\s*\n|^[ \t]*//[^\n]*\n)*)^[ \t]*(?:pub(?:\([a-z]+\))? )?mod ' + re.escape(stem) + r';', txt, re.M)
            if m:
                if 'cfg(test)' in m.group(1): return True
                return is_test_only(c) if c != f and c.endswith('.rs') and parent_dir + '.rs' == c and is_cfg_test_file(c) else False
    return False

def is_cfg_test_file(f):
    return is_test_only(f)

def chunk_info(txt):
    """Return (attrs_text, rest) where rest starts at first item token."""
    i = 0; n = len(txt)
    from rs import skip_ws_comments
    attrs = []
    while True:
        i = skip_ws_comments(txt, i)
        if txt.startswith('#[', i) or txt.startswith('#![', i):
            j = txt.find('[', i); d = 0
            while True:
                if txt[j] == '[': d += 1
                elif txt[j] == ']':
                    d -= 1
                    if d == 0: break
                j += 1
            attrs.append(txt[i:j+1]); i = j + 1
        else: break
    return attrs, txt[i:]

class Node: pass

def parse_region(text, a, b, path, tests_found):
    """Parse items in text[a:b] as a module with src module path `path`. Returns list of entries."""
    ents = []
    for (x, y) in items(text, a, b):
        t = text[x:y]
        attrs, rest = chunk_info(t)
        if any(re.fullmatch(r'#\[test\]', a_) for a_ in attrs):
            name = re.match(r'(?:pub(?:\([a-z]+\))?\s+)?fn\s+(\w+)', rest).group(1)
            full = '::'.join(path + [name])
            ents.append(dict(kind='test', name=name, full=full, text=t, ins=full in S))
            continue
        m = re.match(r'(?:pub(?:\([a-z]+\))?\s+)?mod\s+(\w+)\s*(;|\{)', rest)
        if m:
            if m.group(2) == '{':
                ob = t.index('{', t.index('mod ' + m.group(1)))
                cb = t.rindex('}')
                cfgt = any('cfg(test)' in a_ for a_ in attrs)
                ents.append(dict(kind='inmod', name=m.group(1), cfgtest=cfgt, head=t[:ob+1], attrs=attrs,
                                 body=parse_region(text, x + ob + 1, x + cb, path + [m.group(1)], tests_found),
                                 text=t))
            else:
                ents.append(dict(kind='filemod', name=m.group(1), cfgtest=any('cfg(test)' in a_ for a_ in attrs), text=t))
            continue
        ents.append(dict(kind='other', text=t, attrs=attrs))
    return ents

def count_in(ents):
    n = 0
    for e in ents:
        if e['kind'] == 'test' and e['ins']: n += 1
        elif e['kind'] == 'inmod': n += count_in(e['body'])
    return n

def fix_paths(txt, src_path, keep_super):
    # src_path: src module path of the region (list). super = src_path[:-1]
    def sup(k):
        base = src_path[:len(src_path) - k]
        return 'tcl_compiler::' + '::'.join(base) if base else 'tcl_compiler'
    def repl(m):
        k = m.group(1).count('super')
        if keep_super and k == 1: return m.group(0)
        if keep_super and k >= 2: return sup(k) + '::'
        return sup(k) + '::'
    txt = re.sub(r'(?<![\w:])((?:super::)+)', repl, txt)
    txt = re.sub(r'(?<![\w:])crate::(\w+)', lambda m: ('tcl_compiler::' + m.group(1)) if m.group(1) in TOP else m.group(0), txt)
    return txt


def expand_use(txt):
    """Expand a `use` item into [(path_str, name)] ; name '*' for globs."""
    t = re.sub(r'//[^\n]*', '', txt)
    t = re.sub(r'/\*.*?\*/', '', t, flags=re.S)
    m = re.search(r'\buse\s+(.*?);\s*$', t, re.S)
    if not m: return []
    tree = re.sub(r'\s+', ' ', m.group(1)).strip()
    pos = [0]
    def parse(prefix):
        res = []
        while True:
            # path segment sequence
            m2 = re.compile(r'\s*((?:::)?[\w]+(?:::[\w]+)*(?:::)?|\*)').match(tree, pos[0])
            if tree.startswith('{', pos[0]) or (m2 is None):
                break
            seg = m2.group(1); pos[0] = m2.end()
            if seg == '*':
                res.append((prefix + '::*' if prefix else '*', '*')); return res
            full = (prefix + '::' + seg.strip(':')) if prefix else seg
            if seg.endswith('::'):
                full = full.rstrip(':')
                if tree.startswith('{', pos[0]):
                    pos[0] += 1
                    while True:
                        sub = parse(full)
                        res += sub
                        mm = re.compile(r'\s*,').match(tree, pos[0])
                        if mm: pos[0] = mm.end()
                        if tree.startswith('}', pos[0]) or re.compile(r'\s*\}').match(tree, pos[0]):
                            pos[0] = tree.index('}', pos[0]) + 1; break
                        if pos[0] >= len(tree): break
                    return res
                else:
                    res.append((full + '::*', '*')); return res
            al = re.compile(r'\s+as\s+(\w+)').match(tree, pos[0])
            if al:
                pos[0] = al.end(); res.append((full, al.group(1)))
            else:
                nm = full.split('::')[-1]
                if nm == 'self':
                    full = prefix; nm = prefix.split('::')[-1]
                res.append((full, nm))
            return res
        return res
    return parse('')

def child_names(ppath, txt):
    names = set(re.findall(r'^\s*(?:pub(?:\([a-z: ]+\))?\s+)?mod\s+(\w+)', txt, re.M))
    return names

def parent_uses(ppath, explicit):
    for cand in ('/'.join(ppath) + '.rs', '/'.join(ppath) + '/mod.rs'):
        if os.path.exists(SRC + cand):
            txt = open(SRC + cand).read(); break
    else:
        return ''
    out = []
    for (x, y) in items(txt, 0, len(txt)):
        t = txt[x:y]
        attrs, rest = chunk_info(t)
        if not re.match(r'(?:pub(?:\([a-z: ]+\))?\s+)?use\s', rest): continue
        if any('cfg(test)' in a_ for a_ in attrs): continue
        for path, name in expand_use(rest):
            if name != '*' and name in explicit: continue
            if name == '_' : pass
            path = re.sub(r'^self::', '::'.join(ppath) + '::', path)
            first = path.split('::')[0]
            if first not in ('super', 'crate', 'self') and not first.startswith('tcl_') and first not in ('std', 'core', 'alloc', 'rustc_hash', 'num_bigint', 'smallvec', 'bitflags', 'serde', 'serde_json', 'regex', 'unicode_width', 'unicode_normalization', 'indexmap', 'tcl_compiler') and first in child_names(ppath, txt):
                path = 'tcl_compiler::' + '::'.join(ppath) + '::' + path
            path = fix_paths(path + '::', ppath, False)[:-2] if (path.startswith('super') or path.startswith('crate')) else path
            if path.startswith('tcl_compiler') or True:
                alias = '' if (name == '*' or path.split('::')[-1] == name) else ' as ' + name
                out.append('use %s%s;\n' % (path, alias))
    return ''.join(out)

def explicit_names(ents):
    names = set()
    for e in ents:
        if e['kind'] == 'other':
            attrs, rest = chunk_info(e['text'])
            if re.match(r'(?:pub(?:\([a-z: ]+\))?\s+)?use\s', rest):
                for _, n in expand_use(rest):
                    if n != '*': names.add(n)
    return names

def inject(t):
    # insert install_surfaces after fn body's opening brace
    m = re.search(r'\bfn\s+\w+', t)
    i = m.end(); d = 0; n = len(t)
    from rs import skip_lit
    while i < n:
        c = t[i]
        if c in '([<' : d += 1
        elif c in ')]>':
            if c == '>' and t[i-1] == '-': pass
            else: d -= 1
        elif c == '{' and d <= 0: break
        i += 1
    return t[:i+1] + '\n    crate::install_surfaces();' + t[i+1:]

HEADER = open(ROOT + '/rust/tcl-compiler-it/tests/it_2/unit_p13/alias.rs').read().split('//! Moved')[0]

def emit(ents, src_path, keep_super, indent=''):
    out = []
    explicit = explicit_names(ents)
    for e in ents:
        if e['kind'] == 'test':
            if e['ins']:
                out.append(fix_paths(inject(e['text']), src_path, keep_super))
        elif e['kind'] == 'inmod':
            if count_in(e['body']):
                body = emit(e['body'], src_path + [e['name']], False)
                out.append(e['head'] + body + '\n}')
        elif e['kind'] == 'filemod':
            pass
        else:
            attrs, rest = chunk_info(e['text'])
            if not keep_super and re.fullmatch(r'use super::\*;', rest.strip()):
                out.append(e['text'][:len(e['text'])-len(rest)] if False else '')
                par = src_path[:-1]
                out.append('\nuse tcl_compiler::%s::*;\n' % '::'.join(par))
                out.append(parent_uses(par, explicit))
            else:
                out.append(fix_paths(e['text'], src_path, keep_super))
    return ''.join(out)

def flat_name(f):
    p = modpath(f)[1:]
    return '_'.join(p)

changed = True
while changed:
    changed = False
    for f in list(files):
        if is_test_only(f):
            c = '/'.join(f.split('/')[:-1]) + '.rs'
            if os.path.exists(SRC + c) and is_test_only(c) and c not in files:
                files.append(c); changed = True
files.sort()
report = []
plan = {}
dest_mods = []
for f in files:
    text = open(SRC + f).read()
    mp = modpath(f)
    tonly = is_test_only(f)
    ents = parse_region(text, 0, len(text), mp, None)
    plan[f] = dict(tonly=tonly, ents=ents)
    n = count_in(ents)
    report.append((f, tonly, n))
    if '--dry' in sys.argv: continue
    # compute dest path
    parent_in_dest = False
    if tonly:
        pdir = '/'.join(f.split('/')[:-1])
        for c in (pdir + '.rs',):
            if c in files and is_test_only(c): parent_in_dest = True
    if parent_in_dest:
        rel = '/'.join(modpath(f)[1:])  # e.g. scope/tests/command_resolution
        # dest: flat parent name + child
        pf = '/'.join(f.split('/')[:-1]) + '.rs'
        dpath = flat_name(pf) + '/' + f.split('/')[-1]
    else:
        dpath = flat_name(f) + '.rs'
    if tonly:
        top_src_path = mp
        body = emit(ents, mp, parent_in_dest)
        # add child mod decls
        decls = ''
        for g in files:
            if g != f and is_test_only(g) and '/'.join(g.split('/')[:-1]) + '.rs' == f:
                decls += 'mod %s;\n' % g.split('/')[-1][:-3]
        body = decls + body
        body = re.sub(r'\A(?:\s*//(?!/)[^\n]*\n)+', '', body)
    else:
        # flatten sole inmod with tests; else nest
        regions = [e for e in ents if e['kind'] == 'inmod' and count_in(e['body'])]
        if len(regions) == 1 and regions[0]['name'] == 'tests':
            body = emit(regions[0]['body'], mp + ['tests'], False)
        else:
            body = ''
            for r in regions:
                body += r['head'] + emit(r['body'], mp + [r['name']], False) + '\n}\n\n'
    # file-level `use super::*` in flattened production file test mod -> tcl_compiler::<mp>::*
    seen = set(); keep = []
    for ln in body.split('\n'):
        if re.match(r'use [^{]*;$', ln) :
            if ln in seen: continue
            seen.add(ln)
        keep.append(ln)
    body = '\n'.join(keep)
    hdr = HEADER + '//! Moved from `tcl-compiler/src/%s` (item 264a): these tests read the\n//! command registry, so they run here with the shipped surfaces installed.\n\n' % f
    full = hdr + body.lstrip('\n')
    p = DEST + dpath
    os.makedirs(os.path.dirname(p), exist_ok=True)
    open(p, 'w').write(full)
    if not parent_in_dest: dest_mods.append(flat_name(f))
for r in report:
    print(r)
print(len(S), sum(r[2] for r in report))
if '--dry' not in sys.argv:
    json.dump(dest_mods, open(os.path.dirname(__file__) + '/mods.json', 'w'))

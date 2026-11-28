import re, os, glob
D = '/home/user/tcl-lsp/rust/tcl-compiler-it/tests/it_5/unit_p04/'
for p in sorted(glob.glob(D + '*.rs')):
    t = open(p).read()
    if not re.search(r'^mod \w+ \{$', t, re.M): continue
    # top-level use lines (before first mod), only simple ones
    top = []
    for m in re.finditer(r'^use ([^{};]+);$', t, re.M):
        top.append(m.group(0))
    top = list(dict.fromkeys(top))
    def fix(m):
        head, body = m.group(1), m.group(2)
        have = set(re.findall(r'^\s*use [^{};]+;$', body, re.M))
        have = {h.strip() for h in have}
        add = [u for u in top if u not in have]
        return head + '\n'.join('    ' + u for u in add) + '\n' + body
    n = re.sub(r'^(mod \w+ \{\n)((?:.*?\n)*?)(?=^\}\n)', lambda m: fix(m), t, flags=re.M)
    if n != t:
        open(p, 'w').write(n); print(os.path.basename(p))

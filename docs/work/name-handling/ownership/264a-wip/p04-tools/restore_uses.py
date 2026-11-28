import re, os, sys
SC = os.path.dirname(os.path.abspath(__file__))
D = '/home/user/tcl-lsp/rust/tcl-compiler-it/tests/it_5/unit_p04/'
F = SC + '/fresh/'
n = 0
for root, _, fs in os.walk(F):
    for fn in fs:
        rel = os.path.relpath(os.path.join(root, fn), F)
        cur = D + rel
        if not os.path.exists(cur): continue
        ct = open(cur).read()
        ft = open(os.path.join(root, fn)).read()
        add = []
        for ln in ft.split('\n'):
            m = re.match(r'use ([^{};]*?)(?: as (\w+))?;$', ln)
            if not m: continue
            if ln in ct: continue
            name = m.group(2) or m.group(1).split('::')[-1]
            if name == '*': continue
            if re.search(r'\buse [^;]*\b%s\b[^;]*;' % re.escape(name), ct): continue
            body = ct
            if not re.search(r'(?<![\w:])%s(?![\w])' % re.escape(name), body): continue
            add.append(ln)
        if add:
            # insert after the doc header (first blank line after //! lines)
            idx = ct.find('\n\n', ct.find('//! command registry')) + 2
            ct = ct[:idx] + '\n'.join(add) + '\n' + ct[idx:]
            open(cur, 'w').write(ct); n += len(add)
print('restored', n)

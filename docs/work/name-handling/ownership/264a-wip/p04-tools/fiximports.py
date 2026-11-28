import re, sys, collections
E = open('/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p04/err.txt').read().splitlines()
dels = collections.defaultdict(set)
for l in E:
    m = re.match(r'(\S+\.rs):(\d+):\d+: error\[(E0603|E0432|E0252|E0255)\]', l)
    if not m: continue
    f, ln, code = m.group(1), int(m.group(2)), m.group(3)
    if code in ('E0433','E0412'):
        continue
    dels[f].add(ln)
n = 0
for f, lns in dels.items():
    lines = open('/home/user/tcl-lsp/' + f).read().split('\n')
    for ln in sorted(lns, reverse=True):
        t = lines[ln-1]
        if re.match(r'use [^{]*;$', t.strip()) and t.startswith('use '):
            del lines[ln-1]; n += 1
    open('/home/user/tcl-lsp/' + f, 'w').write('\n'.join(lines))
print('deleted', n)

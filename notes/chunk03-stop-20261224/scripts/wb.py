"""Update section 03 of the whiteboard: check-in time plus optional line edits.
usage: wb.py add <anchor-prefix> <text> | wb.py set <line-prefix> <text>"""
import datetime, sys
p = '/home/user/whiteboard/WHITEBOARD.md'
s = open(p).read()
i = s.index('\n### 03 Optimiser stores', s.index('## Chunks')) + 1
j = s.index('\n### 04', i)
L = s[i:j].split('\n')
now = datetime.datetime.now(datetime.UTC).strftime('%Y-%m-%dT%H:%MZ')
def find(prefix):
    return next(k for k, l in enumerate(L) if l.startswith(prefix))
L[find('- Last check-in:')] = f'- Last check-in: {now}'
if len(sys.argv) > 1:
    op, prefix, text = sys.argv[1:4]
    text = text.replace('@NOW', now)
    k = find(prefix)
    if op == 'add': L.insert(k + 1, text)
    else: L[k] = text
open(p, 'w').write(s[:i] + '\n'.join(L) + s[j:])

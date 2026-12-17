import sys, os
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent))
import snippets
out = Path(__file__).resolve().parent.parent / 'fx'
out.mkdir(exist_ok=True)
n = 0
manifest = []
for i, (sid, mode, body) in enumerate(snippets.S, 1):
    forms = [('T', body + '\n'), ('P', 'proc p {} {\n' + body + '\n}\np\n')] if mode == 'B' else [('R', body + '\n')]
    for tag, text in forms:
        name = f'{i:03d}-{sid}-{tag}'
        (out / f'{name}.tcl').write_text(text)
        manifest.append(name)
        n += 1
(out.parent / 'manifest.txt').write_text('\n'.join(manifest) + '\n')
print(n)

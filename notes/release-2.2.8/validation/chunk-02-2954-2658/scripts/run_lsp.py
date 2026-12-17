#!/usr/bin/env python3
"""Settled LSP diagnostics per fixture in its own one-file workspace; results/lsp-<dialect>.json = {stem: [W210 diags (0-based)]}"""
import json, shutil, subprocess, sys, tempfile
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
root = Path(__file__).resolve().parent.parent
PROBE = '/home/user/tcl-lsp/.claude/skills/tcl-probe/tcl_probe.py'
SERVER = '/home/user/rc/target/debug/tcl-lsp-server'
dialect = sys.argv[1]; workers = int(sys.argv[2]) if len(sys.argv) > 2 else 3
stems = sys.argv[3:] or [p.stem for p in sorted((root / 'fx').glob('*.tcl'))]
work = Path('/tmp/claude-0/s/252694261972/scratchpad/lspws')
def one(stem):
    d = work / dialect / stem; d.mkdir(parents=True, exist_ok=True)
    shutil.copy(root / 'fx' / f'{stem}.tcl', d / f'{stem}.tcl')
    for attempt in range(2):
        p = subprocess.run(['python3', PROBE, 'lsp', 'diagnostics', f'{stem}.tcl', '--server-bin', SERVER, '--server-dir', str(d),
                            '--language-id', dialect, '--settle', '--json'], capture_output=True, timeout=300, cwd=str(d))
        try:
            j = json.loads(p.stdout)
            return stem, [x for x in j['result']['diagnostics'] if x['code'] == 'W210'], j['result'].get('publish')
        except Exception:
            continue
    return stem, None, p.stderr.decode()[:200]
res = {}; pub = {}
out = root / 'results' / f'lsp-{dialect}.json'
with ThreadPoolExecutor(workers) as ex:
    for stem, diags, pb in ex.map(one, stems):
        res[stem] = diags; pub[stem] = pb
out.write_text(json.dumps({'diag': res, 'publish': pub}, indent=1, sort_keys=True))
print(dialect, len(res), 'failures', [s for s, v in res.items() if v is None][:10])

#!/usr/bin/env python3
"""run_lsp.py BIN(fixed|base) DIALECT FIXDIR OUTNAME STEM... : settled LSP W210 (0-based) per fixture in its own one-file workspace.
Writes results/OUTNAME-lsp-BIN-DIALECT.json"""
import json, shutil, subprocess, sys
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
root = Path(__file__).resolve().parent.parent
PROBE = '/home/user/tcl-lsp/.claude/skills/tcl-probe/tcl_probe.py'
SERV = {'fixed': '/home/user/rc2/target/debug/tcl-lsp-server', 'base': '/home/user/rc/target/debug/tcl-lsp-server'}
b, dialect, fixdir, outname = sys.argv[1:5]; stems = sys.argv[5:]
work = Path('/tmp/claude-0/s/252694261972/scratchpad/lspws3121') / b / dialect
def one(stem):
    d = work / stem; d.mkdir(parents=True, exist_ok=True)
    shutil.copy(Path(fixdir) / f'{stem}.tcl', d / f'{stem}.tcl')
    for attempt in range(2):
        p = subprocess.run(['python3', PROBE, 'lsp', 'diagnostics', f'{stem}.tcl', '--server-bin', SERV[b], '--server-dir', str(d),
                            '--language-id', dialect, '--settle', '--json'], capture_output=True, timeout=600, cwd=str(d))
        try:
            j = json.loads(p.stdout)
            return stem, [x for x in j['result']['diagnostics'] if x['code'] == 'W210'], j['result'].get('publish')
        except Exception:
            continue
    return stem, None, p.stderr.decode()[:200]
res = {}; pub = {}
with ThreadPoolExecutor(3) as ex:
    for stem, diags, pb in ex.map(one, stems):
        res[stem] = diags; pub[stem] = pb
(root / 'results' / f'{outname}-lsp-{b}-{dialect}.json').write_text(json.dumps({'diag': res, 'publish': pub}, indent=1, sort_keys=True))
print(b, dialect, len(res), 'failures', [s for s, v in res.items() if v is None][:10], {v for v in pub.values()})

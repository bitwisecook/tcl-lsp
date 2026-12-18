#!/usr/bin/env python3
"""Replay CLI + settled-LSP pairs for a fixture dir against an archived tsv.
usage: replay_pairs.py MODE FIXDIR EXPECTED.tsv OUTDIR
MODE: recorded (FIXDIR/<case>/<file>) | flat (FIXDIR/<stem>.<ext>)
Derived from the steward's tcl02-replay.py (same row format)."""
import concurrent.futures, csv, json, re, subprocess, sys
from pathlib import Path
root = Path('/home/user/rc2')
probe = root / '.claude/skills/tcl-probe/tcl_probe.py'
target = root / 'target/debug'
mode, fix, exp, out_arg = sys.argv[1:5]
out = Path(out_arg).resolve(); out.mkdir(parents=True, exist_ok=True)
profiles = ['tcl8.4', 'tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1']
fix = Path(fix).resolve()
if mode == 'recorded':
    inputs = {s.name: next(s.iterdir()) for s in sorted(fix.iterdir()) if s.is_dir()}
else:
    inputs = {f.stem: f for f in sorted(fix.iterdir())}
expected = {(r['case'], r['dialect']): (r['cli_w210_1based'], r['cli_suppressed_w210_1based'], r['lsp_w210_0based'])
            for r in csv.DictReader(open(exp), delimiter='\t')}
NAME = re.compile(r"Variable '(.*)' is")
def rows_(rows, o):
    return ', '.join(f"{NAME.search(r['message'])[1]} {r['line'+o]}:{r['col'+o]}"
                     for r in sorted(rows, key=lambda r: (r['line'+o], r['col'+o]))) or '∅'
def run(a):
    r = subprocess.run([sys.executable, str(probe), *a], capture_output=True, text=True, timeout=300, cwd=root)
    if r.returncode: raise RuntimeError(f'{a}: {r.returncode}: {r.stderr}: {r.stdout[:300]}')
    d = json.loads(r.stdout); assert not d['binary']['stale'], d['binary']; return d
def cli(dl):
    d = run(['diag', '--json', '--require-fresh', '--show-suppressed', '--code', 'W210', '--dialect', dl,
             '--tcl-bin', str(target / 'tcl'), *map(str, inputs.values())])
    (out / f'{dl}.cli.json').write_text(json.dumps(d, indent=1))
    res = {}
    for case, f in inputs.items():
        m = [r for r in d['diagnostics'] if Path(r['file']).resolve() == f.resolve()]
        res[case, dl] = tuple(rows_([r for r in m if r['suppressed'] == s], '1') for s in (False, True))
    return res
def lsp(case, dl, f):
    iso = out / 'lsp' / case / dl; iso.mkdir(parents=True, exist_ok=True)
    o = iso / f.name; o.write_bytes(f.read_bytes())
    d = run(['lsp', 'diagnostics', str(o), '--json', '--require-fresh', '--settle', '--language-id', dl,
             '--server-bin', str(target / 'tcl-lsp-server'), '--server-dir', str(iso)])
    assert d['result']['publish'] == 'settled'
    rs = [r for r in d['result']['diagnostics'] if r['code'] == 'W210']
    return (case, dl), rows_(rs, '0'), rows_(rs, '1')
with concurrent.futures.ThreadPoolExecutor(max_workers=3) as pool:
    cli_rows = {}
    for r in pool.map(cli, profiles): cli_rows.update(r)
    actual = {}; mism = []
    for key, l0, l1 in pool.map(lambda a: lsp(*a), [(c, d, f) for c, f in inputs.items() for d in profiles]):
        c1, sup = cli_rows[key]; actual[key] = (c1, sup, l0)
        if c1 != l1: mism.append(('CLI/LSP', key, c1, l1))
with (out / 'product.tsv').open('w') as s:
    w = csv.writer(s, delimiter='\t', lineterminator='\n')
    w.writerow(['case', 'dialect', 'cli_w210_1based', 'cli_suppressed_w210_1based', 'lsp_w210_0based'])
    for k, v in sorted(actual.items()): w.writerow((*k, *v))
diff = [(k, expected.get(k), v) for k, v in actual.items() if expected.get(k) != v]
print(f'{len(actual)} pairs; keys equal={actual.keys()==expected.keys()}; receipt mismatches={len(diff)}; cli/lsp disagreements={len(mism)}')
for x in diff[:20] + mism[:20]: print(x)
sys.exit(bool(diff or mism or actual.keys() != expected.keys()))

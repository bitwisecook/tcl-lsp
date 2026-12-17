import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
import subprocess

parser = argparse.ArgumentParser()
parser.add_argument('--worktree', type=Path, required=True)
parser.add_argument('--target-dir', type=Path, required=True)
parser.add_argument('--native-fixture', type=Path, required=True)
parser.add_argument('--output-dir', type=Path, required=True)
args = parser.parse_args()
product_root = args.worktree.resolve()
target = args.target_dir.resolve() / 'debug'
out = args.output_dir.resolve()
out.mkdir(parents=True, exist_ok=False)

source = args.native_fixture.read_text()
blocks = dict(re.findall(r'^test ([^ ]+) (\{\} -body \{\n.*?^\}[^\n]*)$', source, re.M | re.S))
names = {
    'body-write': None,
    'before-body': 'absent',
    'after-body-unset': 'absent',
    'dictionary-read': 'missingDict',
    'missing-body-read': None,
}
assert blocks.keys() == names.keys(), blocks.keys()
expectations = {}
fixtures = {}
for spelling in ('imported', 'qualified'):
    head = 'test' if spelling == 'imported' else '::tcltest::test'
    imports = 'namespace import ::tcltest::test\n' if spelling == 'imported' else ''
    for case, name in names.items():
        stem = f'{spelling}-{case}'
        fixture = out / 'fixtures' / stem / f'{stem}.test'
        fixture.parent.mkdir(parents=True)
        text = f'package require tcltest\n{imports}{head} {case} {blocks[case]}\n'
        fixture.write_text(text)
        fixtures[stem] = fixture
        if name is not None:
            token = name if case == 'dictionary-read' else '$' + name
            lead = text[:text.index(token)]
            expectations[stem] = (name, lead.count('\n') + 1, len(lead.rsplit('\n', 1)[-1]) + 1)

probe = product_root / '.claude/skills/tcl-probe/tcl_probe.py'
dialects = ('tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1')
flags = [flag for dialect in dialects for flag in ('--dialect', dialect)]
contents = subprocess.check_output([
    'python3', str(probe), 'diag', *map(str, fixtures.values()),
    '--tcl-bin', str(target / 'tcl'), '--code', 'W210', '--show-suppressed',
    '--require-fresh', '--json', *flags,
], cwd=product_root)
(out / 'cli.json').write_bytes(contents)
cli = json.loads(contents)
assert not cli['binary']['stale']
assert all(not row['suppressed'] for row in cli['diagnostics'])
actual = Counter(
    (Path(row['file']).stem, row['dialect'], row['message'].split("'")[1], row['line1'], row['col1'])
    for row in cli['diagnostics']
)
expected = Counter((stem, dialect, *row) for stem, row in expectations.items() for dialect in dialects)
assert actual == expected, (actual, expected)

def probe_lsp(stem):
    contents = subprocess.check_output([
        'python3', str(probe), 'lsp', 'diagnostics', str(fixtures[stem]),
        '--language-id', 'tcl8.6', '--settle', '--server-bin', str(target / 'tcl-lsp-server'),
        '--require-fresh', '--json',
    ], cwd=product_root)
    (out / f'{stem}-lsp.json').write_bytes(contents)
    lsp = json.loads(contents)
    assert not lsp['binary']['stale'] and lsp['result']['publish'] == 'settled', stem
    rows = [
        (row['message'].split("'")[1], row['line1'], row['col1'])
        for row in lsp['result']['diagnostics'] if row['code'] == 'W210'
    ]
    expected = [expectations[stem]] if stem in expectations else []
    assert rows == expected, (stem, rows, expected)

with ThreadPoolExecutor(max_workers=2) as pool:
    list(pool.map(probe_lsp, fixtures))
print('40 CLI and 10 settled LSP comparisons match, with zero suppressed W210.')

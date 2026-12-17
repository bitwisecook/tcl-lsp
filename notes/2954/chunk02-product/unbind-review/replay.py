import argparse
from collections import Counter
import json
from pathlib import Path
import shutil
import subprocess

parser = argparse.ArgumentParser()
for name in ('worktree', 'target-dir', 'fixtures', 'output-dir'):
    parser.add_argument('--' + name, type=Path, required=True)
args = parser.parse_args()
root = args.worktree.resolve()
out = args.output_dir.resolve()
out.mkdir(parents=True, exist_ok=False)
probe = root / '.claude/skills/tcl-probe/tcl_probe.py'
target = args.target_dir.resolve() / 'debug'
cases = {
    'strict-unbind': None,
    'quiet-unbind': ('missing', '$missing'),
    'traced-unbind': ('unrelated', '$unrelated'),
    'leave-trace': None,
    'alternate-qualified-unbind': ('missing', '$missing'),
    'qualified-unbind': ('missing', '$missing'),
    'duplicate-spelling': ('with', 'with {}'),
}
dialects = ('tcl8.4', 'tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1')
fixtures = {}
expected = {}
for name, expectation in cases.items():
    directory = out / 'fixtures' / name
    directory.mkdir(parents=True)
    file = directory / (name + '.tcl')
    shutil.copyfile(args.fixtures / file.name, file)
    fixtures[name] = file
    if expectation is not None:
        variable, token = expectation
        source = file.read_text()
        start = source[:source.index(token)]
        expected[name] = (variable, start.count('\n') + 1, len(start.rsplit('\n', 1)[-1]) + 1)

def run(name, *flags):
    blob = subprocess.check_output(['python3', str(probe), *flags, '--json', '--require-fresh'], cwd=root)
    (out / (name + '.json')).write_bytes(blob)
    report = json.loads(blob)
    assert not report['binary']['stale'], name
    return report

def positioned_read(row):
    return row['message'].split("'")[1], row['line1'], row['col1']

for dialect in dialects:
    selection = [name for name in fixtures if name != 'duplicate-spelling' or dialect != 'tcl8.4']
    report = run('cli-' + dialect, 'diag', *map(str, (fixtures[name] for name in selection)),
                 '--dialect', dialect, '--tcl-bin', str(target / 'tcl'), '--code', 'W210', '--show-suppressed')
    assert all(not row['suppressed'] for row in report['diagnostics'])
    found = Counter((Path(row['file']).stem, *positioned_read(row)) for row in report['diagnostics'])
    target_rows = Counter((name, *expected[name]) for name in selection if name in expected)
    assert found == target_rows, (dialect, found, target_rows)

for name, fixture in fixtures.items():
    report = run('lsp-' + name, 'lsp', 'diagnostics', str(fixture), '--language-id', 'tcl8.6',
                 '--server-bin', str(target / 'tcl-lsp-server'), '--settle')
    assert report['result']['publish'] == 'settled', name
    found = [positioned_read(row) for row in report['result']['diagnostics'] if row['code'] == 'W210']
    assert found == ([expected[name]] if name in expected else []), (name, found)

print('34 fresh CLI comparisons and seven settled LSP comparisons match, with no suppressed W210.')

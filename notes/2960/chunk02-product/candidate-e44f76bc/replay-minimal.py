import argparse
import concurrent.futures
import json
import subprocess
from pathlib import Path

PINS = ('tcl8.4', 'tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1')
NAMES = {'bound-first': set(), 'missing-second': {'second'}}
parser = argparse.ArgumentParser()
parser.add_argument('--worktree', type=Path, required=True)
parser.add_argument('--bin-dir', type=Path, required=True)
parser.add_argument('--receipt-dir', type=Path, required=True)
parser.add_argument('--fixtures', type=Path, required=True)
args = parser.parse_args()
probe = args.worktree / '.claude/skills/tcl-probe/tcl_probe.py'
args.receipt_dir.mkdir(parents=True, exist_ok=False)
fixtures = {}
for case in NAMES:
    fixture_dir = args.receipt_dir / 'fixtures' / case
    fixture_dir.mkdir(parents=True)
    filename = f'{case}.tcl'
    fixture = fixture_dir / filename
    fixture.write_bytes((args.fixtures / filename).read_bytes())
    fixtures[case] = fixture

def names(diagnostics):
    return {
        row['message'].split("'")[1]
        for row in diagnostics if row['code'] == 'W210'
    }

def observe(pair):
    case, pin = pair
    fixture = fixtures[case]
    outputs = {
        'cli': [
            'diag', str(fixture), '--dialect', pin, '--tcl-bin', str(args.bin_dir / 'tcl'),
            '--show-suppressed', '--code', 'W210',
        ],
        'lsp': [
            'lsp', 'diagnostics', str(fixture), '--language-id', pin, '--settle',
            '--server-bin', str(args.bin_dir / 'tcl-lsp-server'),
        ],
    }
    for surface, flags in outputs.items():
        contents = subprocess.check_output(
            ['python3', str(probe), *flags, '--require-fresh', '--json'],
            cwd=args.worktree,
        )
        (args.receipt_dir / f'{case}-{pin}-{surface}.json').write_bytes(contents)
        report = json.loads(contents)
        assert not report['binary']['stale'], (case, pin, surface)
        if surface == 'cli':
            diagnostics = report['diagnostics']
            assert not any(row['suppressed'] for row in diagnostics), (case, pin)
        else:
            assert report['result']['publish'] == 'settled', (case, pin)
            diagnostics = report['result']['diagnostics']
        assert names(diagnostics) == NAMES[case], (case, pin, surface, names(diagnostics))
    return case, pin

with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
    for case, pin in pool.map(observe, ((case, pin) for case in NAMES for pin in PINS)):
        print(f'{case} {pin} CLI/LSP match', flush=True)

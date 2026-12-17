#!/usr/bin/env python3
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path


worktree, target, controls, output = (Path(arg).resolve() for arg in sys.argv[1:])
probe = worktree / '.claude/skills/tcl-probe/tcl_probe.py'
native_bins = Path(os.environ['TCL_LSP_TCL_BIN_DIR'])
output.mkdir(parents=True)
profiles = ('8.4', '8.5', '8.6', '9.0', '9.1')
planned = 'planned-input.test'
arrays = ('array-restore.test', 'array-before.test', 'array-other.test')
expected = {
    planned: [(9, 17, 'd')],
    'array-restore.test': [],
    'array-before.test': [(5, 10, 'a(k)')],
    'array-other.test': [(6, 10, 'a(k)')],
}


def run_probe(name, args):
    completed = subprocess.run([sys.executable, str(probe), *args], cwd=worktree,
                               check=True, stdout=subprocess.PIPE)
    (output / name).write_bytes(completed.stdout)
    result = json.loads(completed.stdout)
    assert result['binary']['stale'] is False, name
    return result


def positions(diagnostics):
    return sorted((entry['line1'], entry['col1'], entry['message'].split("'")[1])
                  for entry in diagnostics if entry['code'] == 'W210')


for fixture in (planned, *arrays):
    source = controls / ('planned-input' if fixture == planned else 'array-write')
    local = output / fixture
    shutil.copyfile(source / fixture, local)
    versions = profiles[1:] if fixture == planned else profiles
    for version in versions:
        shell = native_bins / f'tclsh{version}'
        patchlevel = subprocess.run([shell], input=b'puts [info patchlevel]\n',
                                    cwd=output, check=True, capture_output=True)
        assert patchlevel.stdout == (source / f'{version}.version').read_bytes(), version
        (output / f'{version}.version').write_bytes(patchlevel.stdout)
        native = subprocess.run([shell, local.name], cwd=output, check=True,
                                capture_output=True)
        suffix = '' if fixture == planned else '-' + local.stem.removeprefix('array-')
        for stream in ('stdout', 'stderr'):
            record = f'{version}{suffix}.{stream}'
            value = getattr(native, stream)
            (output / record).write_bytes(value)
            assert value == (source / record).read_bytes(), (fixture, version, stream)
    cli = run_probe(f'{local.stem}-cli.json', [
        'diag', '--json', '--require-fresh', '--show-suppressed', '--code', 'W210',
        '--tcl-bin', str(target / 'debug/tcl'),
        *[option for version in versions for option in ('--dialect', f'tcl{version}')],
        str(local),
    ])
    assert len(cli['runs']) == len(versions), fixture
    for version in versions:
        diagnostics = [entry for entry in cli['diagnostics'] if entry['dialect'] == f'tcl{version}']
        assert all(not entry['suppressed'] for entry in diagnostics), (fixture, version)
        assert positions(diagnostics) == expected[fixture], (fixture, version, diagnostics)
    lsp = run_probe(f'{local.stem}-lsp.json', [
        'lsp', 'diagnostics', str(local), '--server-bin', str(target / 'debug/tcl-lsp-server'),
        '--language-id', 'tcl8.6', '--settle', '--json', '--require-fresh',
    ])['result']
    assert lsp['publish'] == 'settled', fixture
    assert positions(lsp['diagnostics']) == expected[fixture], (fixture, lsp['diagnostics'])
    print(f'{fixture}: {len(versions)} pinned native, {len(versions)} fresh CLI, 1 settled LSP')

#!/usr/bin/env python3
import csv
import os
import re
import shlex
import subprocess
from pathlib import Path


scratch = Path(__file__).resolve().parent
fixture = scratch / 'selected-scripts.tcl'
pins = {'8.4': '8.4.20', '8.5': '8.5.19', '8.6': '8.6.18', '9.0': '9.0.5', '9.1': '9.1.0'}
expected_tests = [('missing-1', 'missing'), ('quoted-1', 'quotedOperand'), ('array-1', 'arrayKey')]
env = os.environ.copy()
bins = Path(env['TCL_LSP_TCL_BIN_DIR']).resolve()
env.pop('TCL_LIBRARY', None)
env.pop('TCLLIBPATH', None)
env['LC_ALL'] = 'C'


def run(shell, arguments, stem, stdin=None):
    command = [str(shell), *map(str, arguments)]
    result = subprocess.run(command, cwd=scratch, env=env, input=stdin, capture_output=True, check=False)
    stem.parent.mkdir(parents=True, exist_ok=True)
    display = shlex.join(['env', '-u', 'TCL_LIBRARY', '-u', 'TCLLIBPATH', 'LC_ALL=C', *command])
    if stdin is not None:
        stem.with_suffix('.stdin').write_bytes(stdin)
        display += ' < ' + shlex.quote(str(stem.with_suffix('.stdin')))
    stem.with_suffix('.command').write_text(f'cd {shlex.quote(str(scratch))}\n{display}\nexit_status={result.returncode}\n')
    stem.with_suffix('.stdout').write_bytes(result.stdout)
    stem.with_suffix('.stderr').write_bytes(result.stderr)
    return result.returncode, result.stdout.decode(), result.stderr.decode()


def outcomes(stdout):
    names = re.findall(r'^==== ([^\s]+) FAILED\s*$', stdout, re.M)
    variables = re.findall(r'''^---- errorInfo: can't read "([^"]+)": no such variable$''', stdout, re.M)
    return list(zip(names, variables, strict=True))


all_matched = True
with (scratch / 'results.tsv').open('w', newline='') as stream:
    rows = csv.writer(stream, delimiter='\t', lineterminator='\n')
    rows.writerow(('patchlevel', 'raw_exit_status', 'reported_test_errors', 'raw_final_error', 'verbose_passes', 'verified'))
    for line, pin in pins.items():
        shell = bins / f'tclsh{line}'
        directory = scratch / pin
        assert run(shell, [], directory / 'version', b'puts [info patchlevel]\n') == (0, f'{pin}\n', '')
        status, stdout, stderr = run(shell, [fixture], directory / 'raw')
        final_error = stderr.splitlines()[0] if stderr else ''
        tests = outcomes(stdout)
        extra_status, extra_stdout, extra_stderr = run(shell, [fixture, '-verbose', 'pass error'], directory / 'verbose')
        passes = re.findall(r'^\+\+\+\+ ([^\s]+) PASSED\s*$', extra_stdout, re.M)
        matched = (status == extra_status == 1 and final_error == 'can\'t read "target": no such variable'
                   and tests == outcomes(extra_stdout) == expected_tests and extra_stderr == stderr
                   and passes == ['setup-1', 'duplicate-1'])
        all_matched = all_matched and matched
        rows.writerow((pin, status, ','.join(f'{name}={error}' for name, error in tests), final_error,
                       ','.join(passes), matched))
        print(pin, 'matched' if matched else 'DIFFERENT')

raise SystemExit(not all_matched)

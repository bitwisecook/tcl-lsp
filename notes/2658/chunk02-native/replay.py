#!/usr/bin/env python3
import argparse
import csv
import hashlib
import json
import os
import shlex
import shutil
import subprocess
import tempfile
from pathlib import Path


BUNDLE = Path(__file__).resolve().parent
PINS = {'8.4': '8.4.20', '8.5': '8.5.19', '8.6': '8.6.18', '9.0': '9.0.5', '9.1': '9.1.0'}
MISSING = 'can\'t read "target": no such variable'
TRACE_OUTPUT = 'setter returned\n'
API_CHECK = b'''puts [list [info patchlevel] [catch {trace info variable sentinel}] [catch {trace info execution set}]]
'''


def expected(name, release):
    if name == 'safe' or (release == '8.4' and name == 'rebound-set'):
        return 0, '7 7\n', ''
    if name == 'expanded-inert-text' and release == '8.4':
        return 1, '', 'extra characters after close-brace'
    if name in ('nested-execution-trace', 'prefixed-execution-trace') and release == '8.4':
        return 0, TRACE_OUTPUT + '7 {} 7\n', ''
    if name in ('variable-write-trace-alias', 'nested-execution-trace',
                'prefixed-execution-trace', 'execution-trace-dispatched-set'):
        return 1, TRACE_OUTPUT, MISSING
    return 1, '', MISSING


def run(shell, arguments, stem, stdin=None):
    env = os.environ.copy()
    env.pop('TCL_LIBRARY', None)
    env.pop('TCLLIBPATH', None)
    env['LC_ALL'] = 'C'
    command = [str(shell), *map(str, arguments)]
    process = subprocess.run(command, cwd=stem.parent, env=env, input=stdin,
                             capture_output=True, timeout=5, check=False)
    invoked = shlex.join(['env', '-u', 'TCL_LIBRARY', '-u', 'TCLLIBPATH', 'LC_ALL=C', *command])
    if stdin is not None:
        input_file = stem.with_suffix('.stdin')
        input_file.write_bytes(stdin)
        invoked += ' < ' + shlex.quote(str(input_file))
    stem.with_suffix('.command').write_text(
        f'cd {shlex.quote(str(stem.parent))}\n{invoked}\nexit_status={process.returncode}\n'
    )
    stem.with_suffix('.stdout').write_bytes(process.stdout)
    stem.with_suffix('.stderr').write_bytes(process.stderr)
    return process.returncode, process.stdout.decode(), process.stderr.decode()


def shell_for(release):
    name = f'tclsh{release}'
    setting = os.environ.get('TCL_LSP_TCL_BIN_DIR')
    if setting:
        shell = Path(setting).expanduser().resolve() / name
        if os.access(shell, os.X_OK) and shell.is_file():
            return shell
    command = shutil.which(name)
    if command:
        return Path(command).absolute()
    raise FileNotFoundError(f'cannot find {name}; set TCL_LSP_TCL_BIN_DIR')


def destination(parser, provided):
    if provided is None:
        return Path(tempfile.mkdtemp(prefix='tcl-lsp-2658-native-')).resolve()
    directory = provided.expanduser().resolve()
    if directory.exists() and (not directory.is_dir() or any(directory.iterdir())):
        parser.error('--output-dir must be new or an empty directory')
    directory.mkdir(parents=True, exist_ok=True)
    return directory


def main():
    parser = argparse.ArgumentParser(description='Replay the native #2658 witness and controls.')
    parser.add_argument('--output-dir', type=Path, help='new or empty directory for results and transcripts')
    args = parser.parse_args()
    with (BUNDLE / 'fixture-provenance.tsv').open(newline='') as stream:
        reference = list(csv.DictReader(stream, delimiter='\t'))
    fixtures = {Path(row['fixture']).stem: BUNDLE / 'fixtures' / row['fixture'] for row in reference}
    for row in reference:
        path = BUNDLE / 'fixtures' / row['fixture']
        if hashlib.sha256(path.read_bytes()).hexdigest() != row['sha256']:
            parser.error(f'fixture hash mismatch: {path}')

    directory = destination(parser, args.output_dir)
    results = directory / 'results.tsv'
    matches = 0
    with results.open('w', newline='') as stream:
        rows = csv.writer(stream, delimiter='\t', lineterminator='\n')
        rows.writerow(('patchlevel', 'fixture', 'exit_status', 'stdout_escaped', 'stderr_first_line', 'reference_match'))
        for release, pin in PINS.items():
            logs = directory / pin
            logs.mkdir()
            try:
                shell = shell_for(release)
            except FileNotFoundError as error:
                parser.error(str(error))
            probe = run(shell, [], logs / 'version-and-trace-api', API_CHECK)
            if probe != (0, f'{pin} 0 0\n', ''):
                parser.error(f'{shell}: unexpected patchlevel or trace API; see {logs / "version-and-trace-api.stdout"}')
            for name, fixture in fixtures.items():
                status, stdout, stderr = run(shell, [fixture], logs / name)
                summary = stderr.split('\n', 1)[0]
                matched = (status, stdout, summary) == expected(name, release) and (bool(status) or not stderr)
                rows.writerow((pin, name, status, json.dumps(stdout)[1:-1], summary, matched))
                matches += matched
    total = len(PINS) * len(fixtures)
    print(f'{results} — {matches}/{total} matched')
    return matches != total


if __name__ == '__main__':
    raise SystemExit(main())

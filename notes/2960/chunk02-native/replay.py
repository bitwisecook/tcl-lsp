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
MISSING_MSG = 'can\'t read "msg": no such variable'


def run(shell, arguments, stem, stdin=None):
    env = os.environ.copy()
    env.pop('TCL_LIBRARY', None)
    env.pop('TCLLIBPATH', None)
    env['LC_ALL'] = 'C'
    command = [str(shell), *map(str, arguments)]
    result = subprocess.run(command, cwd=stem.parent, env=env, input=stdin,
                            capture_output=True, timeout=5, check=False)
    command_line = shlex.join(['env', '-u', 'TCL_LIBRARY', '-u', 'TCLLIBPATH', 'LC_ALL=C', *command])
    if stdin is not None:
        input_file = stem.with_suffix('.stdin')
        input_file.write_bytes(stdin)
        command_line += ' < ' + shlex.quote(str(input_file))
    stem.with_suffix('.command').write_text(
        f'cd {shlex.quote(str(stem.parent))}\n{command_line}\nexit_status={result.returncode}\n'
    )
    stem.with_suffix('.stdout').write_bytes(result.stdout)
    stem.with_suffix('.stderr').write_bytes(result.stderr)
    return result.returncode, result.stdout.decode(), result.stderr.decode()


def get_pin(parser, release):
    name = f'tclsh{release}'
    bin_dir = os.environ.get('TCL_LSP_TCL_BIN_DIR')
    if bin_dir:
        shell = Path(bin_dir).expanduser().resolve() / name
        if os.access(shell, os.X_OK) and shell.is_file():
            return shell
    command = shutil.which(name)
    if command:
        return Path(command).absolute()
    parser.error(f'cannot find {name}; set TCL_LSP_TCL_BIN_DIR')


def main():
    parser = argparse.ArgumentParser(description='Replay the exact #2960 native reference fixtures.')
    parser.add_argument('--output-dir', type=Path, help='new or empty directory for results and transcripts')
    args = parser.parse_args()
    for line in (BUNDLE / 'fixture-sha256.txt').read_text().splitlines():
        digest, fixture = line.split()
        if hashlib.sha256((BUNDLE / fixture).read_bytes()).hexdigest() != digest:
            parser.error(f'fixture hash mismatch: {fixture}')
    if args.output_dir is None:
        directory = Path(tempfile.mkdtemp(prefix='tcl-lsp-2960-native-')).resolve()
    else:
        directory = args.output_dir.expanduser().resolve()
        if directory.exists() and (not directory.is_dir() or any(directory.iterdir())):
            parser.error('--output-dir must be new or an empty directory')
        directory.mkdir(parents=True, exist_ok=True)
    results = directory / 'results.tsv'
    expected = {'a3': (1, 'some text\n', MISSING_MSG), 'a0': (0, 'some text\n\n', '')}
    matches = 0
    with results.open('w', newline='') as stream:
        rows = csv.writer(stream, delimiter='\t', lineterminator='\n')
        rows.writerow(('patchlevel', 'fixture', 'exit_status', 'stdout_escaped', 'stderr_first_line', 'reference_match'))
        for release, pin in PINS.items():
            shell = get_pin(parser, release)
            logs = directory / pin
            logs.mkdir()
            version = run(shell, [], logs / 'version', b'puts [info patchlevel]\n')
            if version != (0, f'{pin}\n', ''):
                parser.error(f'{shell} did not report Tcl {pin}; see {logs / "version.stdout"}')
            for name, reference in expected.items():
                status, stdout, stderr = run(shell, [BUNDLE / f'{name}.tcl'], logs / name)
                summary = stderr.split('\n', 1)[0]
                read_site_matches = '"return $msg"' in stderr if name == 'a3' else not stderr
                matched = (status, stdout, summary) == reference and read_site_matches
                rows.writerow((pin, name, status, json.dumps(stdout)[1:-1], summary, matched))
                matches += matched
    total = len(PINS) * len(expected)
    print(f'{results} — {matches}/{total} matched')
    return matches != total


if __name__ == '__main__':
    raise SystemExit(main())

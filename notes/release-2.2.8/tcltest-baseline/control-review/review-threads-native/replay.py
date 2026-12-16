#!/usr/bin/env python3
import argparse
import csv
import hashlib
import os
import re
import shlex
import shutil
import subprocess
import tempfile
from pathlib import Path


BUNDLE = Path(__file__).resolve().parent
PINS = {'8.4': '8.4.20', '8.5': '8.5.19', '8.6': '8.6.18', '9.0': '9.0.5', '9.1': '9.1.0'}
API_CHECK = b'puts [list [info patchlevel] [llength [info commands ::dict]]]\n'
SUMMARY = re.compile(r'^.*:\s+Total\s+(\d+)\s+Passed\s+(\d+)\s+Skipped\s+(\d+)\s+Failed\s+(\d+)\s*$', re.M)


def shell_for(release):
    command = f'tclsh{release}'
    configured = os.environ.get('TCL_LSP_TCL_BIN_DIR')
    if configured:
        path = Path(configured).expanduser().resolve() / command
        if path.is_file() and os.access(path, os.X_OK):
            return path
    path = shutil.which(command)
    if path:
        return Path(path).absolute()
    raise FileNotFoundError(f'cannot find {command}; set TCL_LSP_TCL_BIN_DIR')


def run(shell, arguments, log, stdin=None):
    command = ['env', '-u', 'TCL_LIBRARY', '-u', 'TCLLIBPATH', 'LC_ALL=C', str(shell), *map(str, arguments)]
    done = subprocess.run(command, cwd=log.parent, input=stdin, capture_output=True,
                          timeout=10, check=False)
    rendered = shlex.join(command)
    if stdin is not None:
        input_file = log.with_suffix('.stdin')
        input_file.write_bytes(stdin)
        rendered += ' < ' + shlex.quote(str(input_file))
    log.with_suffix('.command').write_text(
        f'cd {shlex.quote(str(log.parent))}\n{rendered}\nexit_status={done.returncode}\n'
    )
    log.with_suffix('.stdout').write_bytes(done.stdout)
    log.with_suffix('.stderr').write_bytes(done.stderr)
    return done.returncode, done.stdout.decode(), done.stderr.decode()


def main():
    parser = argparse.ArgumentParser(description='Replay the five #3066 Tcltest review cases and their controls.')
    parser.add_argument('--output-dir', type=Path, help='new or empty directory for results and transcripts')
    args = parser.parse_args()
    with (BUNDLE / 'fixtures.tsv').open(newline='') as stream:
        cases = list(csv.DictReader(stream, delimiter='\t'))
    fixtures = {row['case']: BUNDLE / 'fixtures' / (row['case'] + '.test') for row in cases}
    for row in cases:
        path = fixtures[row['case']]
        if hashlib.sha256(path.read_bytes()).hexdigest() != row['sha256']:
            parser.error(f'fixture hash mismatch: {path}')
    if args.output_dir is None:
        out = Path(tempfile.mkdtemp(prefix='tcl-lsp-3066-replay-')).resolve()
    else:
        out = args.output_dir.expanduser().resolve()
        if out.exists() and (not out.is_dir() or any(out.iterdir())):
            parser.error('--output-dir must be new or an empty directory')
        out.mkdir(parents=True, exist_ok=True)
    results = out / 'results.tsv'
    matches = 0
    with results.open('w', newline='') as stream:
        writer = csv.writer(stream, delimiter='\t', lineterminator='\n')
        writer.writerow(('patchlevel', 'case', 'script_exit', 'total', 'passed', 'skipped', 'failed',
                         'expected_tcl_completion', 'expected_tcl_result', 'verdict'))
        for release, pin in PINS.items():
            shell = shell_for(release)
            logs = out / pin
            logs.mkdir()
            has_dict = release != '8.4'
            if run(shell, [], logs / 'version-and-dict', API_CHECK) != (0, f'{pin} {int(has_dict)}\n', ''):
                parser.error(f'wrong patchlevel or dict availability; see {logs / "version-and-dict.stdout"}')
            for case in cases:
                name = case['case']
                status, stdout, stderr = run(shell, [fixtures[name]], logs / name)
                groups = SUMMARY.findall(stdout)
                skip = case['requires_dict_update'] == 'True' and not has_dict
                expected = ('1', '0', '1', '0') if skip else ('1', '1', '0', '0')
                matching_pass = f'++++ {name} PASSED' in stdout
                matched = status == 0 and not stderr and groups == [expected] and matching_pass != skip
                count_fields = groups[0] if len(groups) == 1 else ('', '', '', '')
                writer.writerow((pin, name, status, *count_fields, case['expected_tcl_completion'],
                                 case['expected_tcl_result'], 'skip' if skip and matched else 'pass' if matched else 'DIFFERENT'))
                matches += matched
    total = len(PINS) * len(cases)
    print(f'{results} — {matches}/{total} matched including availability skips')
    return matches != total


if __name__ == '__main__':
    raise SystemExit(main())

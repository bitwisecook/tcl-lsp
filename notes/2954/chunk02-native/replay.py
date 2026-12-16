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
from collections import Counter
from dataclasses import dataclass
from pathlib import Path


BUNDLE = Path(__file__).resolve().parent
ARCHIVE_C213 = Path('notes/release-2.2.8/c213/tcl-results.json')
pins = {'8.4': '8.4.20', '8.5': '8.5.19', '8.6': '8.6.18', '9.0': '9.0.5', '9.1': '9.1.0'}
finite_input = 'x\n\nsentinel\n'


@dataclass(frozen=True)
class Case:
    finding: str
    name: str
    arguments: tuple[str, ...]
    stdout: str = ''
    error: str = ''
    stdin: str = ''


def first_line(text):
    return text.split('\n', 1)[0]


def make_cases(release, audit_c213):
    cases = []
    for fixture in sorted(audit_c213):
        expected = audit_c213[fixture][release]
        assert expected['code'] == bool(expected['stderr'])
        cases.append(Case('C213', fixture, (f'{fixture}.tcl',),
                          expected['stdout'], first_line(expected['stderr'])))

    cases.extend((
        Case('C220', 'rebound', ('rebound.tcl',), 'side\n'),
        Case('C220', 'builtin', ('builtin.tcl',),
             error='can\'t read "z": no such variable' if release == '8.4' else ''),
        Case('C220', 'rebound-explicit-read', ('rebound-explicit-read.tcl',),
             error='can\'t read "absent": no such variable'),
        Case('C222', 'local-binding', ('local-binding.tcl',), 'local\n1\n'),
        Case('C222', 'parray-default-handler', ('parray-default-handler.tcl',), 'a(k) = v\n1\n'),
        Case('C222', 'local-binding-explicit-read', ('local-binding-explicit-read.tcl',),
             error='can\'t read "a": no such variable'),
        Case('C222', 'library-missing', ('library-missing.tcl',), error='"a" isn\'t an array'),
    ))

    c33_outputs = {'2268-report': 'yes\n', 'ie-if': 'yes\n\n', 'ie-braced': 'yes\n\n',
                   'ie-cmdkey': 'yes\n\n', 'ie-return': '1\n', 'ctl-literal-y': 'no\n',
                   'b1': '0\n', 'b2': ''}
    for fixture, stdout in c33_outputs.items():
        cases.append(Case('C33', fixture, (f'{fixture}.tcl',), stdout))
    for fixture in ('a1', 'a2', 'a3'):
        cases.append(Case('C33', fixture, (f'{fixture}.tcl',), error='can\'t read "a": no such variable'))

    c39_outputs = {'u0': '7\n1\n', 'u1': '7\n', 'u2': '7\n1\n', 'u3': '7\n', 'u4': '7\n1\n', 'c6': '7\n'}
    for fixture, stdout in c39_outputs.items():
        cases.append(Case('C39', fixture, ('oracle.tcl', f'{fixture}.tcl'), stdout))
    for fixture in ('c0', 'c1', 'c2', 'c3', 'c4', 'c5'):
        cases.append(Case('C39', fixture, ('oracle.tcl', f'{fixture}.tcl'), error='can\'t read "g": no such variable'))
    cases.extend((
        Case('C39', 'c6-branch-taken', ('oracle-with-argv.tcl', 'c6.tcl', 'run-branch'),
             error='can\'t read "g": no such variable'),
        Case('C39', 'after-merge', ('oracle-with-argv.tcl', 'after-merge.tcl'), '7\n'),
    ))

    for fixture in ('scalar', 'scalar-cond', 'array', 'w1', 'w6'):
        cases.append(Case('C198', f'{fixture}-definition', (f'{fixture}.tcl',)))
        for opt in ('m', 'n'):
            if fixture in ('scalar', 'array'):
                expected = 'next {}\n' if opt == 'm' else 'next sentinel\n'
                cases.append(Case('C198', f'{fixture}-opt-{opt}',
                                  ('invoke-stdin.tcl', f'{fixture}.tcl', opt), expected, stdin=finite_input))
            else:
                cases.append(Case('C198', f'{fixture}-opt-{opt}', ('invoke.tcl', f'{fixture}.tcl', opt)))
    cases.extend((
        Case('C198', 'array-miscompile', ('array-miscompile.tcl',), 'yes\n'),
        Case('C198', 'test-host-while', ('test-host-while.tcl',), 'yes\n\n'),
    ))
    cases.extend((
        Case('C198', 'scalar-real-read-bound', ('invoke-stdin.tcl', 'scalar-real-read.tcl', 'm'),
             '1\nnext {}\n', stdin=finite_input),
        Case('C198', 'scalar-real-read-missing', ('invoke-stdin.tcl', 'scalar-real-read.tcl', 'n'),
             error='can\'t read "x": no such variable', stdin=finite_input),
    ))
    return cases


def run(shell, arguments, cwd, stdin, env, transcript):
    command = [str(shell), *map(str, arguments)]
    process = subprocess.run(command, cwd=cwd, input=stdin.encode(), env=env,
                             capture_output=True, timeout=5, check=False)
    transcript.parent.mkdir(parents=True, exist_ok=True)
    transcript.with_suffix('.stdout').write_bytes(process.stdout)
    transcript.with_suffix('.stderr').write_bytes(process.stderr)
    transcript.with_suffix('.stdin').write_text(stdin)
    transcript.with_suffix('.command').write_text(
        f'cd {shlex.quote(str(cwd))}\n'
        f'env -u TCL_LIBRARY -u TCLLIBPATH LC_ALL=C {shlex.join(command)} '
        f'< {shlex.quote(str(transcript.with_suffix(".stdin")))}\n'
        f'exit_status={process.returncode}\n'
    )
    return process.returncode, process.stdout.decode(), process.stderr.decode()


def find_audit_root(parser, provided):
    if provided is not None:
        candidates = [provided.expanduser().resolve()]
    else:
        candidates = [BUNDLE, *BUNDLE.parents, Path.cwd(), *Path.cwd().parents]
    for candidate in candidates:
        if (candidate / ARCHIVE_C213).is_file():
            return candidate
    parser.error(f'cannot find {ARCHIVE_C213}; pass --audit-root')


def prepare_output(parser, provided):
    if provided is None:
        return Path(tempfile.mkdtemp(prefix='tcl-lsp-2954-native-')).resolve()
    run_dir = provided.expanduser().resolve()
    if run_dir.exists() and (not run_dir.is_dir() or any(run_dir.iterdir())):
        parser.error('--output-dir must be new or an empty directory')
    run_dir.mkdir(parents=True, exist_ok=True)
    return run_dir


def assemble_fixtures(audit, destination):
    with (BUNDLE / 'fixture-provenance.tsv').open(newline='') as stream:
        for row in csv.DictReader(stream, delimiter='\t'):
            relative = Path(row['finding'], row['fixture'])
            supplemental = BUNDLE / 'supplemental' / relative
            source = supplemental if supplemental.is_file() else audit / row['source']
            content = source.read_bytes()
            if hashlib.sha256(content).hexdigest() != row['sha256']:
                raise ValueError(f'fixture hash mismatch: {source}')
            fixture = destination / relative
            fixture.parent.mkdir(parents=True, exist_ok=True)
            fixture.write_bytes(content)


def find_shell(release, bin_dir):
    name = f'tclsh{release}'
    if bin_dir is not None:
        shell = bin_dir / name
        if shell.is_file() and os.access(shell, os.X_OK):
            return shell
    command = shutil.which(name)
    if command:
        return Path(command).absolute()
    raise FileNotFoundError(f'cannot find {name}; set TCL_LSP_TCL_BIN_DIR')


def main():
    parser = argparse.ArgumentParser(description='Replay the native #2954 reference fixtures.')
    parser.add_argument('--audit-root', type=Path, help='audit checkout with the original fixtures')
    parser.add_argument('--output-dir', type=Path, help='new or empty directory for fixtures, results and transcripts')
    args = parser.parse_args()
    audit = find_audit_root(parser, args.audit_root)
    run_dir = prepare_output(parser, args.output_dir)
    fixtures = run_dir / 'fixtures'
    try:
        assemble_fixtures(audit, fixtures)
    except (OSError, ValueError) as error:
        parser.error(str(error))

    env = os.environ.copy()
    env.pop('TCL_LIBRARY', None)
    env.pop('TCLLIBPATH', None)
    env['LC_ALL'] = 'C'
    bin_setting = env.get('TCL_LSP_TCL_BIN_DIR')
    bin_dir = Path(bin_setting).expanduser().resolve() if bin_setting else None
    c213 = json.loads((audit / ARCHIVE_C213).read_text())
    archived_cases = {path.stem for path in (fixtures / 'C213').glob('*.tcl')}
    if len(c213) != 17 or set(c213) != archived_cases:
        parser.error('expected reference results for 17 archived C213 cases')

    tally = Counter()
    results = run_dir / 'results.tsv'
    with results.open('w', newline='') as stream:
        writer = csv.writer(stream, delimiter='\t', lineterminator='\n')
        writer.writerow(('patchlevel', 'finding', 'case', 'exit_status', 'stdout_escaped', 'stderr_first_line', 'reference_match'))
        for release, pin in pins.items():
            try:
                shell = find_shell(release, bin_dir)
            except FileNotFoundError as error:
                parser.error(str(error))
            destination = run_dir / 'transcripts' / pin
            version = run(shell, [BUNDLE / 'version.tcl'], run_dir, '', env, destination / 'version')
            if version != (0, f'{pin}\n', ''):
                parser.error(f'{shell} did not report Tcl {pin}; see {destination / "version.stdout"}')
            for case in make_cases(release, c213):
                cwd = fixtures / case.finding
                transcript = destination / case.finding / case.name
                status, stdout, stderr = run(shell, case.arguments, cwd, case.stdin, env, transcript)
                summary = first_line(stderr)
                matches = (status == bool(case.error) and stdout == case.stdout and summary == case.error)
                writer.writerow((pin, case.finding, case.name, status, json.dumps(stdout)[1:-1], summary, matches))
                tally['runs'] += 1
                tally['errors'] += status != 0
                tally['mismatches'] += not matches
    print(f'{results} — {tally["runs"]} runs, {tally["errors"]} nonzero exits, {tally["mismatches"]} mismatches')
    return bool(tally['mismatches'])


if __name__ == '__main__':
    raise SystemExit(main())

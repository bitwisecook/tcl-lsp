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
MANIFEST = Path('rust/tcl-dialect/data/reference-toolchains.tsv')
BASELINE = Path('notes/release-2.2.8/tcltest-baseline')


def find_root(parser, option, provided, marker, anchors):
    if provided is not None:
        root = provided.expanduser().resolve()
        if (root / marker).is_file():
            return root
        parser.error(f'{option}={root} is missing {marker}')
    for anchor in anchors:
        for candidate in (anchor, *anchor.parents):
            if (candidate / marker).is_file():
                return candidate
    parser.error(f'cannot find {marker}; pass {option}')


def fixture_cases(audit):
    baseline = audit / BASELINE
    source_2117 = audit / 'notes/2117'
    fixtures_2117 = source_2117 / 'fresh-check'
    helper_2117 = baseline / 'run-2117.tcl'
    repros = baseline / 'repros'
    order_failures = {'same-command-before': 'sameBefore', 'skipped-branch': 'skipped'}
    setup_failures = {'cleanup-does-not-seed-body': 'cleanupOnly'}
    return [
        ('2117-imported', fixtures_2117 / 'imported/repro.test', 1, {}, helper_2117),
        ('2117-qualified', fixtures_2117 / 'qualified/repro.test', 1, {}, helper_2117),
        ('2117-missing', fixtures_2117 / 'missing/repro.test', 1, {'test1': 'missing'}, helper_2117),
        ('2117-imported-early', fixtures_2117 / 'imported-early/repro.test', 1, {'test1': 'err'}, helper_2117),
        ('2117-qualified-early', fixtures_2117 / 'qualified-early/repro.test', 1, {'test1': 'err'}, helper_2117),
        ('2912-exact', repros / '2912/exact/repro.test', 1, {'anchor-1': 'absent'}, None),
        ('2912-proc', repros / '2912/proc/repro.tcl', None, {'p': 'missing'}, None),
        ('2913-exact', repros / '2913/exact/repro.test', 2, {'second-1': 'absent'}, None),
        ('2913-first-removed', repros / '2913/first-removed/repro.test', 1, {'second-1': 'absent'}, None),
        ('2915-exact', repros / '2915/exact/repro.test', 1, {'qualified-1': 'absent'}, None),
        ('2915-imported', repros / '2915/imported/repro.test', 1, {'qualified-1': 'absent'}, None),
        ('2959-order-imported', source_2117 / 'ordered-body/order-controls.test', 4, order_failures, None),
        ('2959-order-qualified', BUNDLE / 'order-controls-qualified.test', 4, order_failures, None),
        ('2959-nested-setup-imported', BUNDLE / 'nested-setup-controls.test', 2, setup_failures, None),
        ('2959-nested-setup-qualified', BUNDLE / 'nested-setup-controls-qualified.test', 2, setup_failures, None),
    ]


def run(shell, arguments, stem):
    env = os.environ.copy()
    env.pop('TCL_LIBRARY', None)
    env.pop('TCLLIBPATH', None)
    env['LC_ALL'] = 'C'
    command = [shell, *arguments]
    result = subprocess.run(command, cwd=stem.parent, env=env, capture_output=True, check=False)
    stem.with_suffix('.stdout').write_bytes(result.stdout)
    stem.with_suffix('.stderr').write_bytes(result.stderr)
    with stem.with_suffix('.command').open('w') as stream:
        print(shlex.join([*map(str, command)]), file=stream)
        print(f'exit_status={result.returncode}', file=stream)
    return result.returncode, result.stdout.decode('utf-8'), result.stderr.decode('utf-8')


def check_fixtures(shell, session, pinned, fixtures, writer):
    mismatches = 0
    for name, fixture, total, failures, helper in fixtures:
        if total is None:
            status, stdout, stderr = run(shell, [fixture], session / name)
            observed = re.findall(r'can\'t read "([^"\n]+)": no such variable', stderr)
            matched = (status == 1 and not stdout and observed == list(failures.values()))
            summary = ('', '', '', '')
            actual = observed
        else:
            args = [BUNDLE / 'summarise.tcl', fixture]
            if helper:
                args.append(helper)
            status, stdout, stderr = run(shell, args, session / name)
            groups = re.findall(r'^.*:\s+Total\s+(\d+)\s+Passed\s+(\d+)\s+Skipped\s+(\d+)\s+Failed\s+(\d+)\s*$', stdout, re.MULTILINE)
            names = re.findall(r'^==== (\S+) FAILED\s*$', stdout, re.MULTILINE)
            variables = re.findall(r'^---- errorInfo: can\'t read "([^"\n]+)": no such variable$', stdout, re.MULTILINE)
            summary = groups[0] if len(groups) == 1 else ('', '', '', '')
            expected = (total, total - len(failures), 0, len(failures))
            actual = [f'{name}={variable}' for name, variable in zip(names, variables)]
            matched = (status == 0 and not stderr and summary == tuple(map(str, expected))
                       and names == list(failures) and variables == list(failures.values()))
        mismatches += not matched
        writer.writerow((pinned, name, status, *summary, ','.join(actual), 'match' if matched else 'DIFFERENT'))
    return mismatches


def prepare_output(parser, provided):
    if provided is None:
        return Path(tempfile.mkdtemp(prefix='tcltest-native-replay-')).resolve()
    out = provided.expanduser().resolve()
    if out.exists() and (not out.is_dir() or any(out.iterdir())):
        parser.error('--output-dir must be new or an empty directory')
    out.mkdir(parents=True, exist_ok=True)
    return out


def find_shell(release, bin_dir):
    name = f'tclsh{release}'
    if bin_dir is not None:
        shell = bin_dir / name
        if shell.is_file() and os.access(shell, os.X_OK):
            return shell
    command = shutil.which(name)
    return Path(command).absolute() if command else None


def main():
    parser = argparse.ArgumentParser(description='Replay the tcltest baseline on exact native Tcl pins.')
    parser.add_argument('--repo-root', type=Path, help='product checkout with the reference-toolchain manifest')
    parser.add_argument('--audit-root', type=Path, help='audit checkout with the original fixtures')
    parser.add_argument('--output-dir', type=Path, help='new or empty directory for results and transcripts')
    parser.add_argument('releases', nargs='*', help='release lines to replay (default: all manifest pins)')
    args = parser.parse_args()

    repo = find_root(parser, '--repo-root', args.repo_root, MANIFEST, (Path.cwd(), BUNDLE))
    audit = find_root(parser, '--audit-root', args.audit_root, BASELINE / 'run-2117.tcl', (BUNDLE, Path.cwd()))
    manifest = repo / MANIFEST
    toolchains = [line.split('\t') for line in manifest.read_text().splitlines() if line and not line.startswith('#')]
    selected = args.releases or [release for release, _, _ in toolchains]
    if set(selected) - {release for release, _, _ in toolchains}:
        parser.error('unknown release line')

    fixtures = fixture_cases(audit)
    fixture_paths = {fixture for _, fixture, _, _, _ in fixtures}
    fixture_paths.update(helper for _, _, _, _, helper in fixtures if helper)
    fixture_paths.update((BUNDLE / 'summarise.tcl', BUNDLE / 'version.tcl', manifest))
    for path in sorted(fixture_paths):
        if not path.is_file():
            parser.error(f'missing input {path}')

    bin_setting = os.environ.get('TCL_LSP_TCL_BIN_DIR')
    bin_dir = Path(bin_setting).expanduser().resolve() if bin_setting else None
    out = prepare_output(parser, args.output_dir)
    (out / 'fixture-sha256.txt').write_text(''.join(f'{hashlib.sha256(path.read_bytes()).hexdigest()}  {path}\n' for path in sorted(fixture_paths)))
    results = out / 'results.tsv'
    mismatches = 0
    with results.open('w', newline='') as stream:
        writer = csv.writer(stream, delimiter='\t', lineterminator='\n')
        writer.writerow(('patchlevel', 'fixture', 'exit_status', 'total', 'passed', 'skipped', 'failed', 'missing_reads', 'verdict'))
        for release, pinned, _ in toolchains:
            if release not in selected:
                continue
            shell = find_shell(release, bin_dir)
            if shell is None:
                writer.writerow((pinned, '[missing wrapper]', '', '', '', '', '', '', 'UNAVAILABLE'))
                mismatches += 1
                continue
            session = out / pinned
            session.mkdir()
            status, stdout, stderr = run(shell, [BUNDLE / 'version.tcl'], session / 'version')
            actual = stdout.splitlines()
            if status != 0 or len(actual) != 4 or actual[0] != pinned or stderr:
                writer.writerow((pinned, '[invalid pin]', status, '', '', '', '', '; '.join(actual), 'UNAVAILABLE'))
                mismatches += 1
                continue
            binary = Path(actual[3])
            (session / 'tclsh.sha256').write_text(f'{hashlib.sha256(binary.read_bytes()).hexdigest()}  {binary}\n')
            mismatches += check_fixtures(shell, session, pinned, fixtures, writer)
    print(f'{results} — {mismatches} mismatches or unavailable pins')
    return bool(mismatches)


if __name__ == '__main__':
    raise SystemExit(main())

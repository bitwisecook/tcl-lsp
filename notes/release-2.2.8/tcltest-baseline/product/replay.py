#!/usr/bin/env python3
"""Replay the archived Tcltest W210 matrix on a built product worktree."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import csv
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile


BUNDLE = Path(__file__).resolve().parent
DIALECTS = ('tcl8.4', 'tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1')
RESULT_FIELDS = ('cli_w210_1based', 'cli_suppressed_w210_1based', 'lsp_w210_0based')


def read_table(name):
    with (BUNDLE / name).open(encoding='utf-8', newline='') as source:
        return {row['case']: row for row in csv.DictReader(source, delimiter='\t')}


def run_probe(worktree, options):
    command = [sys.executable, '.claude/skills/tcl-probe/tcl_probe.py', *options,
               '--json', '--require-fresh']
    done = subprocess.run(command, cwd=worktree, capture_output=True, text=True, check=False)
    if done.returncode:
        raise ValueError(f'Probe failed ({done.returncode}): {done.stderr.strip()}')
    data = json.loads(done.stdout)
    if data['binary']['stale'] or 'newest_source' not in data['binary']:
        raise ValueError(f'Probe did not confirm binary freshness: {data["binary"]}')
    return data


def format_rows(rows, base, *, reasons=False):
    entries = []
    for row in rows:
        prefix = "Variable '"
        suffix = "' is read before it is set"
        message = row['message'] or row['code']
        if message.startswith(prefix) and message.endswith(suffix):
            message = message.removeprefix(prefix).removesuffix(suffix)
        line, column = row[f'line{base}'], row[f'col{base}']
        location = f'{line}:{column}' if line is not None else 'positionless'
        reason = f' ({row["reason"]})' if reasons else ''
        entries.append(f'{message} {location}{reason}')
    return ', '.join(entries) or '∅'


def observe_case(args, case, fixture, tcl, server):
    flags = [flag for dialect in args.dialect for flag in ('--dialect', dialect)]
    cli = run_probe(args.worktree, ['diag', str(fixture), '--tcl-bin', str(tcl),
                                   '--show-suppressed', '--code', 'W210', *flags])
    summaries = {item['dialect']: item for item in cli['summary']}
    if len(cli['summary']) != len(args.dialect) or summaries.keys() != set(args.dialect):
        raise ValueError(f'{case}: CLI probe did not report all selected dialects')
    outcome = []
    binaries = [cli['binary']]
    for dialect in args.dialect:
        published = run_probe(args.worktree, ['lsp', 'diagnostics', str(fixture),
                                            '--server-bin', str(server), '--language-id', dialect, '--settle'])
        result = published['result']
        if result['publish'] != 'settled':
            raise ValueError(f'{case} {dialect}: LSP diagnostics did not settle')
        binaries.append(published['binary'])
        rows = [row for row in cli['diagnostics'] if row['dialect'] == dialect]
        if summaries[dialect]['exit_code'] not in (0, 1) or summaries[dialect]['shown_after_filter'] != len(rows):
            raise ValueError(f'{case} {dialect}: incomplete CLI diagnostics')
        outcome.append({
            'case': case,
            'dialect': dialect,
            'cli_w210_1based': format_rows([row for row in rows if not row['suppressed']], 1),
            'cli_suppressed_w210_1based': format_rows([row for row in rows if row['suppressed']], 1, reasons=True),
            'lsp_w210_0based': format_rows([row for row in result['diagnostics'] if row['code'] == 'W210'], 0),
        })
    return outcome, binaries


def binary_identity(path):
    info = path.stat()
    return info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns


def main():
    manifest = read_table('fixtures.tsv')
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--worktree', type=Path, required=True, help='product checkout with built binaries')
    parser.add_argument('--audit-root', type=Path, required=True, help='checkout containing the archived notes')
    parser.add_argument('--target-dir', type=Path, help='Cargo target directory, relative to the worktree if needed')
    parser.add_argument('--profile', default='debug', help='directory under the Cargo target directory')
    parser.add_argument('--case', choices=manifest, action='append', help='fixture ID, repeatable')
    parser.add_argument('--dialect', choices=DIALECTS, action='append', help='Tcl profile, repeatable')
    parser.add_argument('--jobs', choices=(1, 2), type=int, default=2)
    parser.add_argument('--check-baseline', action='store_true', help='exit 1 for any difference from baseline.tsv')
    args = parser.parse_args()
    args.worktree = args.worktree.resolve()
    args.audit_root = args.audit_root.resolve()
    args.case = list(dict.fromkeys(args.case or manifest))
    args.dialect = list(dict.fromkeys(args.dialect or DIALECTS))
    target = args.worktree / (args.target_dir or 'target') / args.profile
    tcl, server = target / 'tcl', target / 'tcl-lsp-server'
    try:
        identities = [binary_identity(executable) for executable in (tcl, server)]
        head = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=args.worktree, text=True).strip()
        status = subprocess.check_output(['git', 'status', '--porcelain', '--untracked-files=no'],
                                         cwd=args.worktree, text=True).strip()
        print(f'Product HEAD {head}; tracked worktree {"modified" if status else "clean"}', file=sys.stderr)
        outcomes = []
        binaries = {}
        with tempfile.TemporaryDirectory(prefix='tcltest-w210-') as scratch:
            fixtures = {}
            for case in args.case:
                source = args.audit_root / manifest[case]['path']
                content = source.read_bytes()
                if hashlib.sha256(content).hexdigest() != manifest[case]['sha256']:
                    raise ValueError(f'Fixture hash differs from the archived input: {source}')
                fixture = Path(scratch) / case / source.name
                fixture.parent.mkdir()
                fixture.write_bytes(content)
                fixtures[case] = fixture
            with ThreadPoolExecutor(max_workers=args.jobs) as executor:
                jobs = [executor.submit(observe_case, args, case, fixture, tcl, server)
                        for case, fixture in fixtures.items()]
                for job in jobs:
                    results, metadata = job.result()
                    outcomes.extend(results)
                    for entry in metadata:
                        binaries[entry['path']] = entry
        if identities != [binary_identity(executable) for executable in (tcl, server)]:
            raise ValueError('A product executable changed during the replay')
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(error, file=sys.stderr)
        return 2

    for entry in binaries.values():
        print(f'Fresh {entry["path"]} ({entry["mtime"]}); newest source '
              f'{entry["newest_source"]} ({entry["newest_source_mtime"]})', file=sys.stderr)
    writer = csv.DictWriter(sys.stdout, ('case', 'dialect', *RESULT_FIELDS), delimiter='\t', lineterminator='\n')
    writer.writeheader()
    writer.writerows(outcomes)
    if args.check_baseline:
        baseline = read_table('baseline.tsv')
        changed = [f'{row["case"]} {row["dialect"]}' for row in outcomes
                   if any(row[field] != baseline[row['case']][field] for field in RESULT_FIELDS)]
        if changed:
            print('Different from baseline: ' + ', '.join(changed), file=sys.stderr)
            return 1
    return 0


if __name__ == '__main__':
    raise SystemExit(main())

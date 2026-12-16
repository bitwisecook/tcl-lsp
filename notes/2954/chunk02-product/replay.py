#!/usr/bin/env python3
"""Replay the archived #2954 product diagnostic fixtures on built binaries."""

import argparse
from collections import Counter, defaultdict
from concurrent.futures import FIRST_COMPLETED, ThreadPoolExecutor, wait
import csv
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import re
import shlex
import subprocess
import sys


NATIVE = Path('notes/2954/chunk02-native')
DIALECTS = ('tcl8.6', 'tcl8.4', 'tcl8.5', 'tcl9.0', 'tcl9.1')
DRIVERS = {('C39', 'oracle.tcl'), ('C39', 'oracle-with-argv.tcl'),
           ('C198', 'invoke.tcl'), ('C198', 'invoke-stdin.tcl')}
EXPECTED_W210 = {
    ('C213', 'different-frame.tcl'): ('x', '1:41'),
    ('C213', 'scalar-read-first.tcl'): ('x', '1:18'),
    ('C213', 'unrelated-scalar.tcl'): ('x', '1:35'),
    ('C213', 'x4.tcl'): ('a(j)', '3:11'),
    ('C220', 'rebound-explicit-read.tcl'): ('absent', '2:6'),
    ('C222', 'local-binding-explicit-read.tcl'): ('a', '5:32'),
    ('C222', 'library-missing.tcl'): ('a', None),
    ('C33', 'a1.tcl'): ('a', '1:31'),
    ('C33', 'a2.tcl'): ('a', '1:32'),
    ('C33', 'a3.tcl'): ('a', None),
    ('C39', 'c0.tcl'): ('g', '2:10'),
    ('C39', 'c1.tcl'): ('g', '2:10'),
    ('C39', 'c2.tcl'): ('g', '4:10'),
    ('C39', 'c3.tcl'): ('g', '3:10'),
    ('C39', 'c4.tcl'): ('g', '4:14'),
    ('C39', 'c5.tcl'): ('g', '2:6'),
    ('C39', 'c6.tcl'): ('g', '3:6'),
    ('C198', 'scalar-real-read.tcl'): ('x', '3:45'),
}
TCL84_W210 = {
    ('C213', 'x3.tcl'): ('a(j)', '3:17'),
    ('C220', 'builtin.tcl'): ('z', '1:1'),
}
W211_WANTS = {'ctl-literal-y.tcl', 'b1.tcl', 'b2.tcl'}
EXTRA_W211 = {'array-miscompile.tcl': {'multi(m)', 'r(m)'},
              'test-host-while.tcl': {'a(x)'}}
DIAG_NAME = re.compile(r"^Variable '(.+?)' (?:is read before it is set|is set but never used)(?:$|[.;])")


def expected(case, dialect):
    if dialect == 'tcl8.4' and case in TCL84_W210:
        return TCL84_W210[case]
    return EXPECTED_W210.get(case, ('', None))


def fixtures(audit, directory):
    native = audit / NATIVE
    result = {}
    with (native / 'fixture-provenance.tsv').open(encoding='utf-8', newline='') as stream:
        for row in csv.DictReader(stream, delimiter='\t'):
            case = row['finding'], row['fixture']
            if case in DRIVERS:
                continue
            relative = Path(*case)
            supplemental = native / 'supplemental' / relative
            source = supplemental if supplemental.is_file() else audit / row['source']
            content = source.read_bytes()
            if hashlib.sha256(content).hexdigest() != row['sha256']:
                raise ValueError(f'Fixture hash differs from the native archive: {source}')
            fixture = directory / relative.parent / relative.stem / relative.name
            fixture.parent.mkdir(parents=True, exist_ok=True)
            if fixture.exists() and fixture.read_bytes() != content:
                raise ValueError(f'Existing staged fixture differs from the native archive: {fixture}')
            if not fixture.exists():
                fixture.write_bytes(content)
            result[case] = fixture
    return result


def probe(worktree, options, receipt):
    command = [sys.executable, '.claude/skills/tcl-probe/tcl_probe.py', *options,
               '--require-fresh', '--json']
    completed = subprocess.run(command, cwd=worktree, capture_output=True, text=True, check=False)
    receipt.parent.mkdir(parents=True, exist_ok=True)
    Path(f'{receipt}.command').write_text(shlex.join(command) + '\n')
    Path(f'{receipt}.stderr').write_text(completed.stderr)
    Path(f'{receipt}.json').write_text(completed.stdout)
    Path(f'{receipt}.status').write_text(f'{completed.returncode}\n')
    if completed.returncode:
        raise ValueError(f'Probe failed ({completed.returncode}) for {receipt}: {completed.stderr.strip()}')
    result = json.loads(completed.stdout)
    if result['binary']['stale'] or 'newest_source' not in result['binary']:
        raise ValueError(f'Probe did not confirm freshness for {receipt}')
    return result


def read_diag_args(dialect, cases, tcl):
    return ['diag', *(str(fixture) for fixture in cases.values()), '--tcl-bin', str(tcl),
            '--show-suppressed', '--dialect', dialect]


def cli_payload(result, cases, worktree, dialect):
    summaries = {row['file']: row for row in result['summary']}
    found = defaultdict(list)
    for row in result['diagnostics']:
        found[row['file']].append(row)
    diagnostics = {}
    for case, fixture in cases.items():
        path = str(fixture.relative_to(worktree) if fixture.is_relative_to(worktree) else fixture)
        summary = summaries.get(path)
        if (not summary or summary['dialect'] != dialect or summary['exit_code'] not in (0, 1)
                or summary['shown_after_filter'] != len(found[path])):
            raise ValueError(f'Missing or inconsistent CLI results for {fixture} ({dialect})')
        diagnostics[case, dialect] = found[path]
    return diagnostics


def lsp_payload(result):
    payload = result['result']
    if payload['publish'] != 'settled' or payload['count'] != len(payload['diagnostics']):
        raise ValueError(f'Incomplete settled LSP diagnostics for {result["file"]}')
    return payload['diagnostics']


def start_at(row, base):
    line, col = row[f'line{base}'], row[f'col{base}']
    return f'{line}:{col}' if line is not None else 'positionless'


def collect(rows, code, *, names=None, suppressed=False):
    result = []
    for row in rows:
        if row.get('suppressed', False) != suppressed or row.get('code') != code:
            continue
        message = row['message'] or code
        match = DIAG_NAME.match(message)
        name = match[1] if match else message
        if names is None or name in names:
            result.append((name, row))
    return sorted(result, key=lambda item: (item[0], item[1]['line0'] or 0, item[1]['col0'] or 0))


def positions(rows, base, *, reasons=False):
    return ', '.join(f'{name} {start_at(row, base)}' + (f' ({row["reason"]})' if reasons else '')
                     for name, row in rows) or '∅'


def note_status(rows, expected_name, expected_site):
    if Counter(name for name, _ in rows) != Counter([expected_name] if expected_name else []):
        return 'name-gap'
    if expected_site and start_at(rows[0][1], 1) != expected_site:
        return 'anchor-gap'
    return 'match'


def results_table(sources, dialects, cli, lsp, lsp_root):
    for case in sources:
        finding, fixture = case
        w211_scope = {'a(x)'} if finding == 'C33' else EXTRA_W211.get(fixture, set())
        for dialect in dialects:
            key = case, dialect
            expected_name, expected_site = expected(case, dialect)
            expect_unused = finding == 'C33' and fixture in W211_WANTS
            wanted_w211 = Counter(['a(x)'] if expect_unused else [])
            cli_rows, lsp_rows = cli.get(key), lsp.get(key)
            cli_w210 = collect(cli_rows, 'W210') if cli_rows is not None else []
            lsp_w210 = collect(lsp_rows, 'W210') if lsp_rows is not None else []
            cli_w211 = collect(cli_rows, 'W211', names=w211_scope) if cli_rows is not None else []
            lsp_w211 = collect(lsp_rows, 'W211', names=w211_scope) if lsp_rows is not None else []
            completed = cli_rows is not None and lsp_rows is not None
            parity = (positions(cli_w210, 0), positions(cli_w211, 0)) == (positions(lsp_w210, 0), positions(lsp_w211, 0))
            # Keep ranges and every unrelated diagnostic in the raw probe receipts.
            max_ends = ', '.join(f'{name} {row["end_line0"]}:{row["end_col0"]}' for name, row in lsp_w210) or '∅'
            yield {
                'finding': finding, 'fixture': fixture, 'dialect': dialect,
                'expected_w210': expected_name or '∅', 'expected_anchor_1based': expected_site or '—',
                'cli_w210_1based': positions(cli_w210, 1) if cli_rows is not None else 'pending',
                'cli_suppressed_w210_1based': positions(collect(cli_rows, 'W210', suppressed=True), 1, reasons=True) if cli_rows is not None else 'pending',
                'lsp_w210_0based': positions(lsp_w210, 0) if lsp_rows is not None else 'pending',
                'lsp_w210_end_0based': max_ends if lsp_rows is not None else 'pending',
                'cli_w210_verdict': note_status(cli_w210, expected_name, expected_site) if cli_rows is not None else 'pending',
                'lsp_w210_verdict': note_status(lsp_w210, expected_name, expected_site) if lsp_rows is not None else 'pending',
                'expected_focussed_w211': 'a(x)' if expect_unused else '∅' if w211_scope else '—',
                'cli_focussed_w211_1based': positions(cli_w211, 1) if cli_rows is not None else 'pending',
                'lsp_focussed_w211_0based': positions(lsp_w211, 0) if lsp_rows is not None else 'pending',
                'cli_focussed_w211_verdict': ('match' if Counter(name for name, _ in cli_w211) == wanted_w211 else 'name-gap') if cli_rows is not None else 'pending',
                'lsp_focussed_w211_verdict': ('match' if Counter(name for name, _ in lsp_w211) == wanted_w211 else 'name-gap') if lsp_rows is not None else 'pending',
                'cli_lsp_focussed_parity': ('agree' if parity else 'differ') if completed else 'pending',
                'lsp_receipt': str(lsp_root / dialect / finding / Path(fixture).stem) + '.json',
            }


def write_table(out, sources, dialects, cli, lsp):
    rows = list(results_table(sources, dialects, cli, lsp, Path('raw/lsp')))
    pending = out / 'results.tsv.partial'
    with pending.open('w', encoding='utf-8', newline='') as stream:
        writer = csv.DictWriter(stream, list(rows[0]), delimiter='\t', lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)
    pending.replace(out / 'results.tsv')


def binary_identity(path):
    stat = path.stat()
    return stat.st_dev, stat.st_ino, stat.st_size, stat.st_mtime_ns


def source_head(worktree):
    return subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=worktree, text=True).strip()


def replay(args, sources, groups):
    target = args.worktree / (args.target_dir or 'target') / args.profile
    tcl, server = target / 'tcl', target / 'tcl-lsp-server'
    identity = {path: binary_identity(path) for path in (tcl, server)}
    head = source_head(args.worktree)
    if args.expect_head and not head.startswith(args.expect_head):
        raise ValueError(f'Product HEAD {head} does not match {args.expect_head}')
    raw = args.output_dir / 'raw'
    jobs = [('cli', dialect, groups['C213'], read_diag_args(dialect, groups['C213'], tcl),
             raw / 'cli' / dialect / 'C213') for dialect in args.dialect if 'C213' in groups]
    for dialect in args.dialect:
        for group, cases in groups.items():
            if group != 'C213':
                jobs.append(('cli', dialect, cases, read_diag_args(dialect, cases, tcl), raw / 'cli' / dialect / group))
        if dialect not in args.lsp_dialect:
            continue
        for case, path in sources.items():
            finding, fixture = case
            options = ['lsp', 'diagnostics', str(path), '--server-bin', str(server),
                       '--language-id', dialect, '--settle']
            jobs.append(('lsp', dialect, case, options, raw / 'lsp' / dialect / finding / Path(fixture).stem))
    cli, lsp, binaries = {}, {}, {}

    def record(data, mode, dialect, cases):
        info = data['binary']
        executable = (tcl if mode == 'cli' else server).resolve()
        mtime = (datetime.fromtimestamp(executable.stat().st_mtime, timezone.utc)
                 .replace(microsecond=0).isoformat().replace('+00:00', 'Z'))
        if info['stale'] or info['path'] != str(executable) or info['mtime'] != mtime:
            raise ValueError(f'Receipt does not match the selected executable: {info}')
        binaries[info['path']] = info
        if mode == 'cli':
            cli.update(cli_payload(data, cases, args.worktree, dialect))
        else:
            lsp[cases, dialect] = lsp_payload(data)

    if args.resume:
        previous = json.loads((args.output_dir / 'provenance.json').read_text())
        if previous['head'] != head:
            raise ValueError(f'Existing receipts belong to another revision: {previous["head"]}')
        pending = []
        for job in jobs:
            mode, dialect, cases, _, receipt = job
            status = Path(f'{receipt}.status')
            if status.exists() and status.read_text().strip() == '0':
                record(json.loads(Path(f'{receipt}.json').read_text()), mode, dialect, cases)
            else:
                pending.append(job)
        print(f'Reusing {len(cli)} CLI and {len(lsp)} LSP observations', flush=True)
        jobs = pending
    try:
        with ThreadPoolExecutor(max_workers=args.jobs) as executor:
            queue = iter(jobs)
            active = {}

            def submit():
                job = next(queue, None)
                if job:
                    mode, dialect, cases, options, receipt = job
                    active[executor.submit(probe, args.worktree, options, receipt)] = (mode, dialect, cases, receipt)

            for _ in range(args.jobs):
                submit()
            while active:
                done, _ = wait(active, return_when=FIRST_COMPLETED)
                for future in done:
                    mode, dialect, cases, receipt = active.pop(future)
                    record(future.result(), mode, dialect, cases)
                    print(receipt.relative_to(raw), flush=True)
                    submit()
                write_table(args.output_dir, sources, args.dialect, cli, lsp)
    finally:
        provenance = {'head': head, 'binary_metadata': list(binaries.values()),
                      'cli_grouped_findings': args.batch_cli, 'cli_dialects': args.dialect,
                      'lsp_dialects': args.lsp_dialect}
        (args.output_dir / 'provenance.json').write_text(json.dumps(provenance, indent=2) + '\n')
        write_table(args.output_dir, sources, args.dialect, cli, lsp)
    if identity != {path: binary_identity(path) for path in identity} or head != source_head(args.worktree):
        raise ValueError('Product executable or checkout changed during replay')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--audit-root', type=Path, required=True)
    parser.add_argument('--worktree', type=Path, required=True)
    parser.add_argument('--output-dir', type=Path, required=True, help='new or empty receipt directory')
    parser.add_argument('--target-dir', type=Path, help='Cargo target directory, relative to the worktree if needed')
    parser.add_argument('--profile', default='debug', help='directory under the Cargo target directory')
    parser.add_argument('--expect-head', help='expected Git revision prefix')
    parser.add_argument('--finding', action='append', help='finding ID, repeatable')
    parser.add_argument('--case', action='append', help='FINDING/FIXTURE, repeatable')
    parser.add_argument('--dialect', action='append', choices=DIALECTS)
    parser.add_argument('--lsp-dialect', action='append', choices=DIALECTS,
                        help='run LSP only for these selected dialects, repeatable')
    parser.add_argument('--batch-cli', action='append', default=[], help='run CLI files together within the named finding')
    parser.add_argument('--jobs', choices=(1, 2, 3, 4), type=int, default=2)
    parser.add_argument('--manifest-only', action='store_true', help='check and copy fixtures without running products')
    parser.add_argument('--resume', action='store_true', help='reuse valid receipts from this revision and binary pair')
    args = parser.parse_args()
    args.dialect = list(dict.fromkeys(args.dialect or DIALECTS))
    args.lsp_dialect = list(dict.fromkeys(args.lsp_dialect or args.dialect))
    if not set(args.lsp_dialect) <= set(args.dialect):
        parser.error('--lsp-dialect must be included among the selected CLI dialects')
    args.worktree = args.worktree.resolve()
    args.audit_root = args.audit_root.resolve()
    args.output_dir = args.output_dir.resolve()
    if not args.resume and args.output_dir.exists() and any(args.output_dir.iterdir()):
        parser.error('--output-dir must be new or empty')
    args.output_dir.mkdir(parents=True, exist_ok=True)
    try:
        archived = fixtures(args.audit_root, args.output_dir / 'fixtures')
        sources = {case: path for case, path in archived.items()
                   if (not args.finding or case[0] in args.finding)
                   and (not args.case or '/'.join(case) in args.case)}
        if not sources:
            parser.error('no archived fixtures matched the selection')
        if args.manifest_only:
            write_table(args.output_dir, sources, args.dialect, {}, {})
            print(f'Verified {len(sources)} selected fixture hashes')
            return 0
        groups = defaultdict(dict)
        for case, source in sources.items():
            group = case[0] if case[0] in args.batch_cli else '-'.join((case[0], Path(case[1]).stem))
            groups[group][case] = source
        replay(args, sources, groups)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(error, file=sys.stderr)
        return 2
    return 0


if __name__ == '__main__':
    raise SystemExit(main())

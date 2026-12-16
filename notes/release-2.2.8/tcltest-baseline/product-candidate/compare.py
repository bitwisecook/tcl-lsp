#!/usr/bin/env python3
import argparse
from collections import Counter
import csv
import hashlib
from pathlib import Path


DIALECTS = ('tcl8.4', 'tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1')
PRODUCT_NOTES = Path('notes/release-2.2.8/tcltest-baseline/product')
RESULT_FIELDS = ('cli_w210_1based', 'cli_suppressed_w210_1based', 'lsp_w210_0based')


def records(file):
    with file.open(newline='') as stream:
        return list(csv.DictReader(stream, delimiter='\t'))


def parse_positions(cell, offset=0):
    parsed = Counter()
    if cell != '∅':
        for entry in cell.split(', '):
            name, position = entry.rsplit(' ', 1)
            line, column = (int(value) + offset for value in position.split(':'))
            parsed[(name, line, column)] += 1
    return parsed


def source_anchors(audit, row, expected):
    source = (audit / row['path']).read_bytes()
    assert hashlib.sha256(source).hexdigest() == row['sha256'], row['path']
    lines = source.decode().splitlines()
    for name, line, column in expected:
        text = lines[line - 1].encode('utf-16-le')
        start = (column - 1) * 2
        target = f'${name}'.encode('utf-16-le')
        assert text[start:start + len(target)] == target, (row['case'], name, line, column)


def main():
    parser = argparse.ArgumentParser(description='Verify the #2959 product replay against the archived source reads.')
    parser.add_argument('--audit-root', type=Path, required=True)
    parser.add_argument('results', type=Path)
    args = parser.parse_args()
    notes = args.audit_root / PRODUCT_NOTES
    manifest = records(notes / 'fixtures.tsv')
    assert len(manifest) == 20
    expected = {}
    for row in manifest:
        reads = parse_positions(row['expected_read_1based'])
        source_anchors(args.audit_root, row, reads)
        expected[row['case']] = reads
    baseline = {row['case']: row for row in records(notes / 'baseline.tsv')}
    outcomes = records(args.results)
    coverage = Counter((row['case'], row['dialect']) for row in outcomes)
    assert coverage == Counter((case, dialect) for case in expected for dialect in DIALECTS), coverage

    failures = 0
    changed, parity, suppressed = Counter(), Counter(), Counter()
    for row in outcomes:
        case, dialect = row['case'], row['dialect']
        cli = parse_positions(row['cli_w210_1based'])
        lsp = parse_positions(row['lsp_w210_0based'], offset=1)
        parity[cli == lsp] += 1
        suppressed[row['cli_suppressed_w210_1based'] != '∅'] += 1
        if any(row[key] != baseline[case][key] for key in RESULT_FIELDS):
            changed[case] += 1
        if cli != expected[case] or lsp != expected[case]:
            print(f'{case} {dialect}: expected {expected[case]}, CLI {cli}, LSP {lsp}')
            failures += 1
    print(f'{len(outcomes)} rows, {len(outcomes) - failures} expected-position matches, '
          f'{parity[True]} CLI/LSP start-position matches, {suppressed[True]} rows with suppressed W210')
    print(f'{sum(changed.values())} rows changed from the archived baseline across {len(changed)} fixtures')
    if changed:
        print('Changed fixtures: ' + ', '.join(f'{case} ({count})' for case, count in changed.items()))
    return bool(failures)


if __name__ == '__main__':
    raise SystemExit(main())

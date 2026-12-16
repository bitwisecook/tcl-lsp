#!/usr/bin/env python3
"""Summarise the scoped #2954 CLI/LSP replay, including incomplete receipts."""

import argparse
from collections import Counter, defaultdict
import csv
import json
from pathlib import Path


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('run', type=Path)
args = parser.parse_args()
with (args.run / 'results.tsv').open(encoding='utf-8', newline='') as stream:
    rows = list(csv.DictReader(stream, delimiter='\t'))
provenance_path = args.run / 'provenance.json'
provenance = json.loads(provenance_path.read_text()) if provenance_path.exists() else {}
cli_dialects = provenance.get('cli_dialects', provenance.get('dialects', []))
lsp_dialects = provenance.get('lsp_dialects', provenance.get('dialects', []))

by_finding = defaultdict(list)
for row in rows:
    by_finding[row['finding']].append(row)

print('# #2954 product diagnostic replay\n')
if provenance:
    print(f'Product revision `{provenance["head"]}`. The CLI scope is {", ".join(cli_dialects)}. '
          f'The settled LSP scope is {", ".join(lsp_dialects)}.\n')
print('CLI source positions are 1-based. LSP source positions are 0-based. Both count UTF-16 code units. '
      'Parity compares visible W210 and, for the C33 and C198 store controls, the focussed W211 rows. '
      'The reported source-anchor comparisons apply to the reads with an explicit expected position in the matrix. '\
      '[Case and profile matrix](results.tsv) · [Product provenance](provenance.json)\n')
print('| Finding | Fresh CLI comparisons | Fresh paired comparisons | Focused CLI/LSP differences | W210 name gaps, CLI/LSP | W210 anchor gaps, CLI/LSP | W211 name gaps, CLI/LSP |')
print('| --- | ---: | ---: | ---: | ---: | ---: | ---: |')
for finding, items in by_finding.items():
    parity = Counter(item['cli_lsp_focussed_parity'] for item in items)
    parity_completed = parity['agree'] + parity['differ']
    statuses = {key: Counter(item[key] for item in items) for key in (
        'cli_w210_verdict', 'lsp_w210_verdict', 'cli_focussed_w211_verdict', 'lsp_focussed_w211_verdict')}
    w210_names = f'{statuses["cli_w210_verdict"]["name-gap"]}/{statuses["lsp_w210_verdict"]["name-gap"]}'
    w210_anchors = f'{statuses["cli_w210_verdict"]["anchor-gap"]}/{statuses["lsp_w210_verdict"]["anchor-gap"]}'
    w211_names = f'{statuses["cli_focussed_w211_verdict"]["name-gap"]}/{statuses["lsp_focussed_w211_verdict"]["name-gap"]}'
    cli_completed = len(items) - statuses['cli_w210_verdict']['pending']
    lsp_planned = sum(item['dialect'] in lsp_dialects for item in items) if lsp_dialects else len(items)
    print(f'| {finding} | {cli_completed}/{len(items)} | {parity_completed}/{lsp_planned} | '
          f'{parity["differ"]} | {w210_names} | {w210_anchors} | {w211_names} |')

fields = ('expected_w210', 'expected_anchor_1based', 'cli_w210_1based', 'lsp_w210_0based',
          'expected_focussed_w211', 'cli_focussed_w211_1based', 'lsp_focussed_w211_0based')
gaps = defaultdict(list)
for row in rows:
    if row['cli_lsp_focussed_parity'] == 'differ' or any(row[key].endswith('-gap') for key in (
        'cli_w210_verdict', 'lsp_w210_verdict', 'cli_focussed_w211_verdict', 'lsp_focussed_w211_verdict')):
        gaps[(row['finding'], row['fixture'], *(row[key] for key in fields))].append(row['dialect'])
if gaps:
    print('\n## Diagnostic or source-anchor gaps\n')
    print('| Case | Tcl profiles | Expected W210 and 1-based anchor | CLI W210, 1-based | LSP W210, 0-based | Expected focussed W211 | CLI focussed W211, 1-based | LSP focussed W211, 0-based |')
    print('| --- | --- | --- | --- | --- | --- | --- | --- |')
    for (finding, fixture, name, anchor, cli, lsp, target_store, cli_store, lsp_store), dialects in gaps.items():
        expected = f'{name} {anchor}' if anchor != '—' else name
        print('| ' + ' | '.join((f'{finding}/{fixture}', ', '.join(dialects), expected, cli,
                                lsp, target_store, cli_store, lsp_store)) + ' |')

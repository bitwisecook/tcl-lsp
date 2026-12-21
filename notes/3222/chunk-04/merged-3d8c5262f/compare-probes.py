from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory

worktree, audit_root, output = map(Path, sys.argv[1:])
sys.path.insert(0, str(audit_root / 'notes/2933/chunk-04/c231'))
from probe import compare, RELEASES


def normalize(entries):
    return Counter(
        (row['line1'], row['col1'], row['code'], row['message'])
        for row in entries if row['code'] and not row.get('suppressed')
    )


fixtures = sorted((audit_root / 'notes/3222/chunk-03-baseline/repros').glob('*.tcl'))
with TemporaryDirectory(dir=output.parent) as tmp, ThreadPoolExecutor(max_workers=4) as pool:
    cases = [
        pool.submit(compare, worktree, Path(tmp), fixture, series)
        for fixture in fixtures for series in RELEASES
    ]
    rows = [case.result() for case in cases]
output.write_text(''.join(json.dumps(row) + '\n' for row in rows))
for row in rows:
    assert not row['cli']['binary']['stale'] and not row['lsp']['binary']['stale'], row['fixture']
    assert normalize(row['cli']['diagnostics']) == normalize(row['lsp']['result']['diagnostics']), (row['fixture'], row['dialect'])
print(f'{len(rows)}/{len(rows)} fresh CLI and settled LSP diagnostic pairs agree')

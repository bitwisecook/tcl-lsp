"""Check C82 outcomes and the separate, already tracked C118 command surface."""
import json
from pathlib import Path
import sys

rows = json.loads(Path(sys.argv[1]).read_text())['rows']
assert len(rows) == 18
for row in rows:
    differences = row['differences_from_archive']
    assert set(differences) == {'standalone'}, row
    assert row['results']['C'] == row['results']['TclVM'], row
    unsupported = 'package prefer is not supported by this runtime\n'
    if row['mode'] == 'file':
        expected = {'status': 1, 'stdout': '', 'stderr': 'error: '+unsupported}
    else:
        hits = 5 if Path(row['fixture']).name == 'probe.tcl' else 1
        expected = {'status': 0, 'stdout': '', 'stderr': unsupported * hits}
    assert row['results']['standalone'] == expected, row
print('18 original C82 TclVM and C Tcl runs match; 18 standalone direct-command results retain the documented C118 refusal.')

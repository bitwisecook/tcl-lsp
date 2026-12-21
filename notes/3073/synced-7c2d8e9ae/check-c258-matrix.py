"""Verify the precise legacy option-roster change caused by merged #3214."""
import json
from pathlib import Path
import re
import sys

report = json.loads(Path(sys.argv[1]).read_text())
expected_rows = {
    ('interp-cancel-control.tcl', '8.4.20'),
    ('interp-cancel-control.tcl', '8.5.19'),
    ('interp-cancel-variants.tcl', '8.5.19'),
    ('interp-cancel-depth.tcl', '8.5.19'),
    ('interp-cancel-unwind.tcl', '8.5.19'),
    ('cn12_running_unwind_recovers.tcl', '8.4.20'),
    ('cn12_running_unwind_recovers.tcl', '8.5.19'),
}
found = set()
assert len(report['rows']) == 75
for row in report['rows']:
    differences = row['differences_from_archive']
    if not differences:
        continue
    assert set(differences) == {'TclVM'}, row
    assert row['mode'] == 'file', row
    key = (Path(row['fixture']).name, row['pin'])
    assert key in expected_rows and key not in found, row
    found.add(key)
    difference = differences['TclVM']
    baseline = dict(difference['expected'])
    baseline['stdout'], substitutions = re.subn(
        r'(bad option "(?:cancel|can)": must be alias), ', r'\1, aliases, ', baseline['stdout']
    )
    assert substitutions and baseline == difference['actual'], row
assert found == expected_rows, found
print('143 product transcripts match the archive. Seven legacy TclVM transcripts differ only by the merged aliases option.')

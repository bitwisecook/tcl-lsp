"""Replay integrated legacy transcripts on the clean pre-C258 baseline."""
import json
from pathlib import Path
import subprocess
import sys

matrix = json.loads(Path(sys.argv[1]).read_text())
product = Path.cwd() / 'target/debug/tclvm'
rows = []
for row in matrix['rows']:
    differences = row['differences_from_archive']
    if not differences:
        continue
    assert set(differences) == {'TclVM'} and row['mode'] == 'file', row
    command = [product, '--tcl-version', row['release'], row['fixture']]
    run = subprocess.run(command, capture_output=True, text=True, timeout=30)
    previous = {'status': run.returncode, 'stdout': run.stdout, 'stderr': run.stderr}
    assert previous == row['results']['TclVM'], row
    rows.append({'pin': row['pin'], 'fixture': row['fixture'], 'result': previous})
assert len(rows) == 7
print(json.dumps({'head': subprocess.check_output(['git', 'rev-parse', 'HEAD'], text=True).strip(),
                  'rows': rows}, indent=2))

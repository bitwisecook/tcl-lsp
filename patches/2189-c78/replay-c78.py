import json
import os
import subprocess
import sys
from pathlib import Path

root = Path(__file__).resolve().parent
build = Path(sys.argv[1]).resolve()
phase = sys.argv[2]
library = Path(os.environ['TCL_PROBE_TCLSH_DIR'])
env = dict(os.environ)
env.pop('TCL_LIBRARY', None)
env.pop('TCLTEST_OPTIONS', None)
counts = {'same': 0, 'different': 0}
for release in ('8.4','8.5','8.6','9.0','9.1'):
    for surface in ('native','standalone'):
        name = 'unknown-arguments.tcl' if surface == 'native' else 'unknown-capture-only.tcl'
        source = root / name
        binary = build / ('tclvm' if surface == 'native' else 'examples/run_script')
        commands = {
            'reference': [str(library / f'tclsh{release}'), str(source)],
            surface: [str(binary), '--tcl-version', release, str(source)],
        }
        results = {}
        for key, command in commands.items():
            p = subprocess.run(command, env=env, capture_output=True, timeout=60)
            results[key] = dict(status=p.returncode, stdout=p.stdout.decode(), stderr=p.stderr.decode())
        same = results[surface] == results['reference']
        counts['same' if same else 'different'] += 1
        print(json.dumps(dict(release=release, surface=surface, fixture=name, same=same, reference=results['reference'], result=results[surface])))
if phase == 'after' and counts['different']:
    sys.exit(1)
if phase == 'before' and not counts['different']:
    sys.exit(1)

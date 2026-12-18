#!/usr/bin/env python3
"""native_replay.py OUT.json GROUPDIR... : run every .tcl/.test under each dir on the 5 pinned tclsh (cwd=fixture dir irrelevant); same JSON shape as the steward's native-probe.py"""
import json, subprocess, sys
from pathlib import Path
pins = {'8.4.20': '8.4', '8.5.19': '8.5', '8.6.18': '8.6', '9.0.5': '9.0', '9.1.0': '9.1'}
rows = {}
for g in sys.argv[2:]:
    d = Path(g); fx = sorted(p for p in d.glob('**/*') if p.suffix in ('.tcl', '.test'))
    comp = []
    for pin, v in pins.items():
        exe = Path.home() / f'.local/bin/tclsh{v}'
        chk = subprocess.run([exe], input='puts [info patchlevel]\n', text=True, capture_output=True, check=True)
        assert chk.stdout.strip() == pin, (exe, chk.stdout)
        for f in fx:
            r = subprocess.run([exe, str(f)], text=True, capture_output=True, timeout=15, stdin=subprocess.DEVNULL)
            comp.append(dict(release=pin, fixture=str(f.relative_to(d)), exit=r.returncode, stdout=r.stdout, stderr=r.stderr))
    rows[d.name] = comp
Path(sys.argv[1]).write_text(json.dumps(rows, indent=2) + '\n')
print({g: len(c) for g, c in rows.items()})

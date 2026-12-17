import json
import subprocess
import sys
from pathlib import Path

pins = {
    '8.4.20': '/usr/local/bin/tclsh8.4',
    '8.5.19': '/usr/local/bin/tclsh8.5',
    '8.6.18': '/opt/homebrew/opt/tcl-tk@8/bin/tclsh8.6',
    '9.0.5': '/usr/local/bin/tclsh9.0',
    '9.1.0': '/opt/homebrew/bin/tclsh9.1',
}
rows = {}
for group in sys.argv[2:]:
    directory = Path(group)
    fixtures = sorted([path for path in directory.glob('**/*') if path.suffix in ('.tcl', '.test')])
    comparisons = []
    for pin, exe in pins.items():
        check = subprocess.run([exe], input='puts [info patchlevel]\n', text=True, capture_output=True, check=True)
        assert check.stdout.strip() == pin, (exe, check.stdout)
        for fixture in fixtures:
            run = subprocess.run([exe, str(fixture)], text=True, capture_output=True, timeout=15)
            comparisons.append(dict(release=pin, fixture=str(fixture.relative_to(directory)), exit=run.returncode, stdout=run.stdout, stderr=run.stderr))
    rows[directory.name] = comparisons
Path(sys.argv[1]).write_text(json.dumps(rows, indent=2)+'\n')
print({group: len(comparisons) for group, comparisons in rows.items()})

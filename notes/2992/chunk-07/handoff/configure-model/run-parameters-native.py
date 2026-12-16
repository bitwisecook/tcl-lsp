import os
from pathlib import Path
import subprocess
import sys

native, fixture, expected = map(Path, sys.argv[1:])
pins = {
    '8.5.19': 'current/bin/tclsh8.5',
    '8.6.16': 'archive/src/tcl8.6.16/unix/tclsh',
    '8.6.18': 'current/bin/tclsh8.6',
    '9.0.4': 'archive/bin/tclsh9.0',
    '9.0.5': 'current/bin/tclsh9.0',
    '9.1b0': 'archive/bin/tclsh9.1',
    '9.1.0': 'current/bin/tclsh9.1',
}
env = dict(os.environ)
env.pop('TCL_LIBRARY', None)
for release, bin_path in pins.items():
    result = subprocess.run([native / bin_path, fixture], env=env, capture_output=True)
    observed = result.returncode, result.stdout, result.stderr
    if release == '8.5.19':
        assert result.returncode == 1 and not result.stdout and b'bad option "-parameters"' in result.stderr, observed
    else:
        assert observed == (0, expected.read_bytes(), b''), (release, observed)
    print(f'{release}\t{observed!r}')

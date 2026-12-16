import os
from pathlib import Path
import subprocess
import sys

native, fixture = map(Path, sys.argv[1:3])
expected = Path(sys.argv[3]).read_bytes() if len(sys.argv) > 3 else b'sample\n1\n1\nsample\n1\n'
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
    assert observed == (0, expected, b''), (release, observed)
    print(f'{release}\t{observed!r}')

import difflib
from pathlib import Path
import subprocess

repo = Path.cwd()
root = Path('/workspace/tcl-lsp-chunk-13-native/tmp/2958')
reference = root.parent / 'reference-bin'
local = repo / 'tmp/chunk-13'
versions = ('8.4', '8.5', '8.6', '9.0', '9.1')
cases = [
    ('runtime', root / 'runtime.tcl', versions, [root / 'bodies.tcl']),
    ('expr-word-rebind', root / 'expr-word-rebind.tcl', versions, []),
    ('catch-rebind', local / '2958-catch-rebind.tcl', versions, []),
    ('list-entry', local / '2958-list-entry.tcl', versions, []),
    ('list-yield', local / '2958-list-yield.tcl', versions[2:], []),
    ('list-index-errors', local / '2958-list-index-errors.tcl', versions[1:], []),
]
count = fail = 0
for name, fixture, releases, args in cases:
    for version in releases:
        a = subprocess.run([reference / f'tclsh{version}', fixture, *args], capture_output=True)
        b = subprocess.run([repo / 'target/debug/tclvm', '--tcl-version', version, fixture, *args], capture_output=True)
        ok = (a.returncode, a.stdout, a.stderr) == (b.returncode, b.stdout, b.stderr)
        count += 1
        fail += not ok
        print(f'{name} Tcl {version} native={a.returncode} product={b.returncode} {"MATCH" if ok else "DIFFER"}', flush=True)
        if not ok:
            for k in ('stdout', 'stderr'):
                print(''.join(difflib.unified_diff(getattr(a,k).decode().splitlines(True), getattr(b,k).decode().splitlines(True), 'tclsh/'+k, 'tclvm/'+k)), end='', flush=True)
print(f'{count-fail}/{count} matched')
raise SystemExit(bool(fail))

import argparse
import difflib
from pathlib import Path
import subprocess

parser = argparse.ArgumentParser()
parser.add_argument('tclvm', type=Path)
parser.add_argument('--reference', type=Path, required=True)
parser.add_argument('--extended', action='store_true', help='include all 50 nested replay controls')
options = parser.parse_args()
product = options.tclvm.resolve()
reference = options.reference.resolve()
root = Path(__file__).resolve().parent
versions = ('8.4', '8.5', '8.6', '9.0', '9.1')
cases = [
    ('runtime', root / 'runtime.tcl', versions, [root / 'bodies.tcl']),
    ('expr-word-rebind', root / 'expr-word-rebind.tcl', versions, []),
    ('catch-rebind', root / '2958-catch-rebind.tcl', versions, []),
    ('list-entry', root / '2958-list-entry.tcl', versions, []),
    ('list-yield', root / '2958-list-yield.tcl', versions[2:], []),
    ('list-index-errors', root / '2958-list-index-errors.tcl', versions[1:], []),
]
if options.extended:
    extended = (
        ('list-multicommand-yield', 'resume-3411c066/list-multicommand-yield.tcl'),
        ('rebound-list', 'nested-list-replay/rebound-list.tcl'),
        ('rebound-lindex-replay', 'statement-lindex-replay/rebound-lindex-replay.tcl'),
        ('list-statement-suspension', 'list-statement-suspension/replay.tcl'),
        ('bare-expr', 'list-replay-word-forms/bare-expr.tcl'),
        ('quoted-expr', 'list-replay-word-forms/quoted-expr.tcl'),
        ('composite-expr', 'list-replay-word-forms/composite-expr.tcl'),
        ('eval-expr', 'list-replay-word-forms/eval-expr.tcl'),
        ('quoted-lindex-replay', 'list-replay-word-forms/quoted-lindex-replay.tcl'),
        ('composite-brackets', 'list-composite-brackets/composite-brackets.tcl'),
    )
    cases.extend((name, root / fixture, versions, []) for name, fixture in extended)
count = fail = 0
for name, fixture, releases, args in cases:
    for version in releases:
        a = subprocess.run([reference / f'tclsh{version}', fixture, *args], capture_output=True)
        b = subprocess.run([product, '--tcl-version', version, fixture, *args], capture_output=True)
        ok = (a.returncode, a.stdout, a.stderr) == (b.returncode, b.stdout, b.stderr)
        count += 1
        fail += not ok
        print(f'{name} Tcl {version} native={a.returncode} product={b.returncode} {"MATCH" if ok else "DIFFER"}', flush=True)
        if not ok:
            for k in ('stdout', 'stderr'):
                print(''.join(difflib.unified_diff(getattr(a,k).decode().splitlines(True), getattr(b,k).decode().splitlines(True), 'tclsh/'+k, 'tclvm/'+k)), end='', flush=True)
print(f'{count-fail}/{count} matched')
raise SystemExit(bool(fail))

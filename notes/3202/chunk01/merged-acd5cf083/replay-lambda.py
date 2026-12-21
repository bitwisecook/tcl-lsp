import json
from pathlib import Path
import subprocess
import sys

checkout = Path(sys.argv[1]).resolve()
fixtures = Path(__file__).resolve().parent
probe = checkout / '.claude/skills/tcl-probe/tcl_probe.py'
server = checkout / 'target/debug/tcl-lsp-server'
refs = Path(sys.argv[2]).resolve()
rows = []
for pin in ('8.4', '8.5', '8.6', '9.0', '9.1'):
    for name, arg in [('expanded', '{*}{}'), ('literal', 'ok')]:
        prefix = f'namespace eval ::T {{}}\nproc ::T::prefix {{}} {{apply {{{{required}} {{return done}}}} {arg}}}\nputs [::T::prefix]\n'
        native = subprocess.run([refs / f'tclsh{pin}'], input='if {[catch {\n' + prefix + '} err]} {puts stderr $err; exit 1}\n', text=True, capture_output=True, timeout=15)
        if pin == '8.4':
            message = ('extra characters after close-brace' if name == 'expanded'
                       else 'invalid command name "apply"')
            assert native.returncode == 1 and message in native.stderr, native
        elif name == 'expanded':
            assert native.returncode == 1 and 'apply lambdaExpr required' in native.stderr, native
        else:
            assert native.returncode == 0 and native.stdout == 'done\n', native
        row = dict(pin=pin, form=name, exit=native.returncode, stdout=native.stdout, stderr=native.stderr)
        if pin in ('8.6', '9.0', '9.1'):
            script = fixtures / f'issue-3202-{name}/main.tcl'
            result = json.loads(subprocess.check_output([
                sys.executable, str(probe), 'lsp', 'symbols', str(script), '--server-bin', str(server),
                '--language-id', 'tcl' + pin, '--require-fresh', '--json',
            ], cwd=checkout, text=True, timeout=45))
            found = any(item['path'] == 'W' for item in result['result']['symbols'])
            assert found == (name == 'literal'), (pin, name, result)
            row['editor_symbol'] = found
        rows.append(row)
print(json.dumps(rows, indent=2))

"""Each program in tclsh, tclvm and the standalone runtime: stdout and the error message must agree."""
import subprocess, sys
from pathlib import Path
VM, RT = sys.argv[1:3]
def run(cmd):
    r = subprocess.run(cmd, capture_output=True, timeout=60, stdin=subprocess.DEVNULL)
    err = r.stderr.decode(errors='replace').strip().splitlines()
    return r.returncode < 0, r.stdout, err[0].removeprefix('error: ') if err else ''
bad = 0
for p in sorted(Path(__file__).with_name('programs').glob('*.tcl')):
    for v in ('8.4', '8.5', '8.6', '9.0', '9.1'):
        if v == '8.4' and p.name.startswith('3664'): continue
        want = run([f'tclsh{v}', str(p)])
        got = [run([VM, '--tcl-version', v, str(p)]), run([RT, '--quiet', '--tcl-version', v, str(p)])]
        same = [g == want for g in got]
        bad += same.count(False)
        print(p.name, v, 'tclvm', 'same' if same[0] else 'DIFFERS', 'standalone', 'same' if same[1] else 'DIFFERS')
        for g, s in zip(got, same):
            if not s: print('   want', want, '\n   got ', g)
print('differences:', bad)

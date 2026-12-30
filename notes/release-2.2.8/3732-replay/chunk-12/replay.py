"""Run each program as a script file in tclsh and both runtimes, per release.

usage: replay.py <tcl-lsp checkout with target/ and tmp/> [version of the checkout]
"""
import difflib, os, subprocess, sys, tempfile
from pathlib import Path

root = Path(sys.argv[1]).resolve()
here = Path(__file__).resolve().parent
pins = ('8.4.20', '8.5.19', '8.6.18', '9.0.5', '9.1.0')


def run(command, library):
    env = {'PATH': os.environ['PATH'], 'HOME': os.environ['HOME'], 'LC_ALL': 'C.UTF-8'}
    if library:
        env['TCL_LIBRARY'] = str(library)
    with tempfile.TemporaryDirectory() as cwd:
        p = subprocess.run(command, cwd=cwd, env=env, capture_output=True, text=True, timeout=60)
    return p.stdout + p.stderr


for program in sorted((here / 'programs').glob('*.tcl')):
    print(f'== {program.name}')
    for pin in pins:
        tree, release = root / f'tmp/tcl{pin}', pin[:3]
        want = run([tree / 'unix/tclsh', program], tree / 'library')
        for name, command in (
            ('tclvm', [root / 'target/vm/debug/tclvm', '--tcl-version', release, program]),
            ('standalone', [root / 'target/rt/debug/examples/run_script', '--quiet', '--tcl-version', release, program]),
        ):
            got = run(command, None)
            print(f'{pin} {name}: {"same" if got == want else "DIFFERS"}')
            if got != want:
                for line in difflib.unified_diff(want.splitlines(), got.splitlines(), 'tclsh', name, n=0, lineterm=''):
                    print('    ' + line)
        if len(want) < 700:
            print('    tclsh: ' + want.rstrip().replace('\n', ' | '))

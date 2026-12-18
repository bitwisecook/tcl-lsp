#!/usr/bin/env python3
"""Non-code-execution taint sinks through a same-frame alias (T101 puts, T102 option injection, T104 socket address,
T103 regex pattern).  Static-only: truth is by construction (the tainted value is written through the alias and
read by the sink argument).  tcl8.6 dialect, fixed vs base.  Writes fixtures/n-*.tcl and results/extra-sinks.json"""
import json, subprocess, pathlib
ROOT = pathlib.Path(__file__).resolve().parent.parent
FX = ROOT / 'fixtures'
SINKS = {'T101-puts': ('puts $x', 'T101'), 'T102-file-delete': ('file delete $x', 'T102'), 'T104-socket': ('socket $x 80', 'T104'),
         'T103-regexp': ('regexp $x abc', 'T103'), 'T100-eval': ('eval $x', 'T100'), 'T105-interp': ('interp eval {} $x', 'T105')}
FORMS = {'direct': ('set x [gets stdin]', None), 'upvar0': ('set x clean\n    upvar 0 x y\n    set y [gets stdin]', None),
         'global': ('set ::x clean\n    global x\n    set x [gets stdin]', '$::x'), 'root-rev': ('set x clean\n    set ::x [gets stdin]', None)}
names = []
for sk, (cmd, code) in SINKS.items():
    for fk, (setup, rd) in FORMS.items():
        body = cmd if rd is None else cmd.replace('$x', rd)
        if fk == 'root-rev':
            text = 'set x clean\nset ::x [gets stdin]\n' + body + '\n'
        else:
            text = 'proc p {} {\n    ' + setup + '\n    ' + body + '\n}\np\n'
        n = f'n-{sk}-{fk}'
        (FX / f'{n}.tcl').write_text(text); names.append((n, code))
res = {}
for which, binp in [('fixed', '/home/user/rc3/target/debug/tcl'), ('base', '/home/user/rc2/target/debug/tcl')]:
    p = subprocess.run([binp, 'diag', '--json', '--dialect', 'tcl8.6'] + [str(FX / f'{n}.tcl') for n, _ in names], capture_output=True, text=True)
    j = json.loads(p.stdout)
    for e in j:
        n = pathlib.Path(e['file']).stem
        res.setdefault(n, {})[which] = [[x['line'], x['column'], x['code']] for x in e['diagnostics'] if x['code'].startswith('T')]
json.dump(res, open(ROOT / 'results/extra-sinks.json', 'w'), indent=0)
print('sink  form  expect  base  fixed')
for n, code in names:
    r = res[n]
    print(n, code, 'base', [x[2] for x in r['base']], 'fixed', [x[2] for x in r['fixed']])

"""First passes inside catch/try beside a script known only at run time: python3 gen.py NEW OLD"""
import itertools, os, re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
SC = {'sw': 'set r [switch $t $s]', 'ca': 'set rc [catch $b m]', 'if': 'if {[catch $b m]} {set q 1}', 'st': 'catch $b', 'sub': 'append o [subst $u]', 'ev': 'eval $b', 'cev': 'set rc [catch {eval $b} m]'}
RD = {'un': 'unset f', 'pu': 'puts $f'}
WR = {'ca': 'catch {%s}', 'cae': 'if {[catch {%s} e]} {set q 2}', 'try': 'try {%s} on error {} {}', 'fin': 'catch {try {%s} finally {set q 3}}', 'two': 'catch {set z 1; %s}', 'cc': 'catch {catch {%s}}'}
LP = {'fe': 'foreach i {1 2} {\n%s\n}', 'wh': 'set k 0\nwhile {$k < 2} {\nincr k\n%s\n}', 'no': '%s'}
OR = {'rs': '{r}\n{x}', 'sr': '{x}\n{r}', 'rsu': '{r}\n{x}\nunset -nocomplain f', 'srs': '{x}\n{r}\n{x}', 'c': 'if {{$c}} {{\n{x}\n}}\n{r}'}
os.makedirs('t', exist_ok=True); L = []
for (a, x), (d, r), (w, y), (l, z), (o, q) in itertools.product(SC.items(), RD.items(), WR.items(), LP.items(), OR.items()):
    n = '.'.join((a, d, w, l, o))
    for k, v in (('set', 'set f 1'), ('not', 'set g 1')):
        body = z % q.format(r=y % r, x=x)
        base = 'proc p {s t b u c} {\nset o {}\n%s\n}\np {a {' + v + '}} a {' + v + '} {[' + v + ']} 1\n'
        open(f't/{n}.{k}.tcl', 'w').write(base % body)
        trace = 'if {[info exists f]} {puts OK} else {puts FAIL}; ' + r
        open(f't/{n}.{k}.or', 'w').write(base % z % q.format(r=y % trace, x=x) if 0 else base % (z % q.format(r=y % trace, x=x)))
    L.append(n)
def truth(n):
    r = [subprocess.run(['/tmp/steward/bin/tclsh8.6', f't/{n}.{k}.or'], capture_output=True, text=True).stdout.split() for k in ('set', 'not')]
    return 'fails' if 'FAIL' in r[0] else 'runs'
def warned(b):
    out = subprocess.run([f'/tmp/steward/bin/tcl-{b}', 'diag', '--dialect', 'tcl8.6'] + [f't/{n}.set.tcl' for n in L], capture_output=True, text=True).stdout
    return {m[1] for m in re.finditer(r"t/([a-z.]+)\.set\.tcl:\d+:\d+: \S+ +W21[03] .*'f'", out)}
with ThreadPoolExecutor(4) as e: T = dict(zip(L, e.map(truth, L)))
R = [warned(b) for b in sys.argv[1:]]
for t in ('fails', 'runs'):
    N = {n for n in L if T[n] == t}
    print(t, len(N), *(f'{b}: {len(N & r)}' for b, r in zip(sys.argv[1:], R)), 'new', len((N & R[0]) - R[1]), 'gone', len((N & R[1]) - R[0]), sorted((N & R[0]) - R[1] if t == 'runs' else (N & R[1]) - R[0])[:20])

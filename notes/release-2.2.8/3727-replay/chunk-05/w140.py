"""W140 against tclsh 8.6: python3 gen.py NEW OLD. An eval fails if the child does not exist when it runs."""
import itertools, os, subprocess, sys, random, collections
from concurrent.futures import ThreadPoolExecutor
EV = 'interp eval c {set y 1}'
W = {'p': '%s', 'if1': 'if 1 {%s}', 'if0': 'if 0 {%s}', 'fe': 'foreach i {1 2} {%s}', 'wh': 'set n 0; while {$n < 2} {incr n; %s}',
     'for': 'for {set n 0} {$n < 2} {incr n} {%s}', 'ca': 'catch {%s}', 'try': 'try {%s} finally {set q 1}', 'ns': 'namespace eval n {%s}'}
A = {'c': 'interp create c', 'cc': 'catch {interp create c}', 'd': 'interp delete c', 'dr': 'drop', 'ci': 'if 1 {interp create c}', 'di': 'if 1 {drop}', 'd0': 'if 0 {drop}', 'x': 'set z 1'}
P = {}
for a, b, w in itertools.product(A, A, W):
    P[f's.{a}.{b}.{w}'] = f'interp create c\n{A[a]}\n{A[b]}\n{W[w] % EV}\n'
for a, b, w in itertools.product(('c', 'cc', 'd', 'dr', 'x'), ('c', 'cc', 'dr', 'x'), ('fe', 'wh', 'for')):
    v = '$i' if w == 'fe' else '$n'
    for k, e in (('e', EV), ('e2', f'if {{{v} == 2}} {{{EV}}}'), ('ce', f'catch {{{EV}}}')):
        P[f'l.{a}.{b}.{w}.{k}'] = f'interp create c\ninterp delete c\n' + W[w] % f'{A[a]}; {e}; {A[b]}' + '\n'
for a, b, w in itertools.product(A, A, W):
    P[f'q.{a}.{b}.{w}'] = f'proc go {{}} {{\ninterp create c\n{A[a]}\n{A[b]}\n{W[w] % EV}\n}}\ngo\n'
PRE = 'proc drop {} {interp delete c}\n'
TR = 'proc __ev {} {if {[interp exists c]} {puts OK} else {puts FAIL; error "could not find interpreter"}}\n'
os.makedirs('t', exist_ok=True)
def run(it):
    k, s = it
    p = f't/{k}.tcl'; q = f't/{k}.or'
    open(p, 'w').write(PRE + s); open(q, 'w').write(TR + PRE + s.replace(EV, '__ev'))
    r = subprocess.run(['/tmp/steward/bin/tclsh8.6', q], capture_output=True, text=True, timeout=10).stdout.split()
    truth = 'fails' if 'FAIL' in r else 'runs' if 'OK' in r else 'never'
    return k, truth, ['W140' in subprocess.run([f'/tmp/steward/bin/tcl-{b}', 'diag', '--dialect', 'tcl8.6', p], capture_output=True, text=True).stdout for b in sys.argv[1:]]
with ThreadPoolExecutor(4) as e: R = list(e.map(run, P.items()))
print(len(R), 'programs', collections.Counter(t for _, t, _ in R))
for i, b in enumerate(sys.argv[1:]):
    c = collections.Counter((t, w[i]) for _, t, w in R)
    print(b, 'right', c['fails', True], 'missing', c['fails', False], 'false', c['runs', True], 'on an eval that never runs', c['never', True])
print('new false', [k for k, t, w in R if t == 'runs' and w[0]][:12])
print('missing', [k for k, t, w in R if t == 'fails' and not w[0]][:40])
print('lost against v2.2.7', [k for k, t, w in R if t == 'fails' and not w[0] and w[-1]][:40])

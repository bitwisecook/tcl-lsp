"""Diagnostics of two builds on definition words reached through uplevel, on six dialects."""
import subprocess, sys, itertools, os
from concurrent.futures import ThreadPoolExecutor
new, old = sys.argv[1:3]
W = ['method', 'superclass', 'constructor', 'destructor', 'forward', 'export', 'unexport', 'mixin', 'filter', 'variable', 'self', 'private', 'property', 'classmethod', 'initialise', 'option', 'delegate', 'typemethod', 'component', 'inherit', 'public', 'nosuch', 'renamemethod', 'deletemethod']
S = {
 'up1': 'proc h {{}} {{uplevel 1 {{{w} a {{}} {{}}}}}}\noo::class create C {{h}}\n',
 'up0': 'proc h {{}} {{uplevel #0 {{{w} a {{}} {{}}}}}}\nh\n',
 'def': 'oo::class create C {{}}\noo::define C {{{w} a {{}} {{}}}}\n',
 'inl': 'oo::class create C {{}}\noo::define C {w} a {{}} {{}}\n',
 'ns': 'proc h {{ns}} {{namespace eval $ns {{{w} a {{}} {{}}}}}}\n',
 'nsq': 'namespace eval ::oo::define {{proc x {{}} {{uplevel 1 {{{w} a}}}}}}\n',
 'top': '{w} a {{}} {{}}\n',
 'snit': 'package require snit\nproc h {{}} {{uplevel 1 {{{w} a {{}} {{}}}}}}\nsnit::type T {{h}}\n',
 'tool': 'package require tool\nproc h {{}} {{uplevel 1 {{{w} a {{}} {{}}}}}}\ntool::class create T {{h}}\n',
 'q': 'proc h {{}} {{uplevel 1 {{::oo::define::{w} a}}}}\n',
}
os.makedirs('u', exist_ok=True)
def run(a):
    d, s, w = a
    p = f'u/{d}-{s}-{w}.tcl'
    open(p, 'w').write(S[s].format(w=w))
    return a, [subprocess.run([f'/tmp/steward/bin/tcl-{b}', 'diag', '--dialect', d, p], capture_output=True, text=True).stdout for b in (new, old)]
L = list(itertools.product(['tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1'], S, W))
with ThreadPoolExecutor(4) as e: R = list(e.map(run, L))
bad = [a for a, (x, y) in R if x != y]
print(len(R), 'programs', 'W123 in', sum('W123' in x for _, (x, _) in R), 'differ', len(bad), bad[:20])

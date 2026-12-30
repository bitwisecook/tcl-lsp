"""The suites the sweep left with failures, run by `tclvm` itself. The tests
start child interpreters; tcltest's `interpreter` is a launcher which gives
those the same release, since a bare `tclvm` is 9.0.

usage: tclvm-suites.py <pinned-toolchain-tmp> <tclvm> <scratch directory>
"""
import concurrent.futures, os, re, subprocess, sys
from pathlib import Path
tmp, tclvm, work = (Path(a).resolve() for a in sys.argv[1:])
def one(job):
    pin, stem = job
    tree = tmp / f'tcl{pin}'
    out = []
    for name, command in (('C', [tree / 'unix/tclsh']), ('tclvm', [tclvm, '--tcl-version', pin[:3]])):
        cwd = work / pin / name / stem; cwd.mkdir(parents=True, exist_ok=True)
        launcher = cwd / 'interpreter'
        arguments = ', '.join(f'"{a}"' for a in command)
        subprocess.run(['cc', '-o', launcher, '-x', 'c', '-'], input=f'''#include <unistd.h>
#include <string.h>
int main(int n, char **v) {{ char *a[n + 4]; char *c[] = {{{arguments}}}; int k = sizeof c / sizeof *c;
memcpy(a, c, sizeof c); memcpy(a + k, v + 1, n * sizeof *v); return execv(*a, a); }}'''.encode(), check=True)
        driver = cwd / 'driver.tcl'
        test = tree / 'tests' / f'{stem}.test'
        driver.write_text(f'package require tcltest\nnamespace import ::tcltest::*\n::tcltest::interpreter {launcher}\nset argv0 {test}\nsource {test}\n')
        env = {k: os.environ[k] for k in ('PATH', 'HOME')} | {'LC_ALL': 'C.UTF-8', 'TCL_LIBRARY': str(tree / 'library'), 'LD_LIBRARY_PATH': str(tree / 'unix')}
        p = subprocess.run(['timeout', '-k5', '200', *command, driver], cwd=cwd, env=env, capture_output=True, stdin=subprocess.DEVNULL)
        text = (p.stdout + p.stderr).decode('utf-8', 'backslashreplace')
        (cwd / 'out').write_text(text)
        total = re.findall(r'Total\s+\d+\s+Passed\s+(\d+)\s+Skipped\s+(\d+)\s+Failed\s+(\d+)', text)
        out.append(('/'.join(total[-1]) if total else f'no summary, status {p.returncode}', dict.fromkeys(re.findall(r'^==== (\S+).* FAILED\s*$', text, re.M))))
    return '\t'.join((pin, stem, out[0][0], out[1][0], ' '.join(t for t in out[1][1] if t not in out[0][1])))
print('pin\tsuite\tC_pass_skip_fail\ttclvm_pass_skip_fail\tfailed only in tclvm')
jobs = [(p, s) for p in ('8.4.20', '8.5.19', '8.6.18', '9.0.5', '9.1.0') for s in ('env', 'tcltest', 'encoding', *(['binary'] if p == '9.1.0' else []))]
with concurrent.futures.ThreadPoolExecutor(3) as pool:
    for row in pool.map(one, jobs): print(row, flush=True)

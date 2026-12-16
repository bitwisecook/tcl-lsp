import concurrent.futures
import json
import os
from pathlib import Path
import re
import subprocess
import sys


root = Path.cwd()
if len(sys.argv) != 3:
    raise SystemExit('usage: python3 sweep.py <pinned-toolchain-tmp> <release-aware-run_test>')
reference = Path(sys.argv[1]).resolve()
runner = Path(sys.argv[2]).resolve()
stems = ('init', 'tcltest', 'binary', 'env', 'utf', 'util', 'tm', 'autoMkindex', 'pkgMkIndex', 'encoding', 'utfext')
pins = ('8.4.20', '8.5.19', '8.6.18', '9.0.5', '9.1.0', '9.0.4', '9.1b0')
summary_pattern = re.compile(r'Total\s+(\d+)\s+Passed\s+(\d+)\s+Skipped\s+(\d+)\s+Failed\s+(\d+)')
failure_pattern = re.compile(r'^====\s+(\S+).*\bFAILED\s*$', re.MULTILINE)
builders = {pin: reference / f'tcl{pin}' for pin in pins}
shells = {pin: reference / 'tcl-bin' / f'tclsh{pin[:3]}' for pin in pins}
for historical in ('9.0.4', '9.1b0'):
    directory = reference / '2177-reference' / f'historical-{historical[:3]}'
    builders[historical] = directory / f'tcl{historical}'
    shells[historical] = directory / 'bin' / f'tclsh{historical[:3]}'

work = root / 'tmp/2998-release-replay'
work.mkdir(exist_ok=True)
overlay = work / 'backend_constraints_compat.tcl'
# The production overlay uses Tcl 8.5's `in` operator. Match its membership
# tests with lsearch so the same exclusions work on 8.4.
original = (root / 'tests/external/backend_constraints.tcl').read_text()
overlay.write_text(re.sub(r'\$(\w+) in (\{[^}]+\})', r'[lsearch -exact \2 $\1] >= 0', original))


def run_one(pin, stem, backend):
    source = builders[pin]
    test = source / 'tests' / f'{stem}.test'
    row = dict(pin=pin, suite=stem, backend=backend)
    if not test.is_file():
        return dict(row, outcome='missing')
    cwd = work / pin / backend / stem
    cwd.mkdir(parents=True, exist_ok=True)
    env = {name: os.environ[name] for name in ('PATH', 'HOME', 'TERM', 'TZ') if name in os.environ}
    env.update(LANG='C.UTF-8', LC_ALL='C.UTF-8', TCL_LIBRARY=str(source / 'library'),
               LD_LIBRARY_PATH=str(source / 'unix'), TCL_BACKEND_CONSTRAINTS=str(overlay))
    if backend == 'C':
        command = [shells[pin], test]
    else:
        env['TCL_SWEEP_RUNTIME_VERSION'] = pin[:3]
        if pin in ('9.0.4', '9.1b0'):
            # The product exposes the current manifest's patchlevel; init.tcl
            # requires that exact patchlevel even in an older native test tree.
            release_library = '9.0.5' if pin == '9.0.4' else '9.1.0'
            env['TCL_LIBRARY'] = str(builders[release_library] / 'library')
        command = [runner, test]
    p = subprocess.run(['timeout', '--kill-after=5', '45', 'prlimit', '--core=0',
                        '--as=3221225472', '--', *command], cwd=cwd, env=env, capture_output=True)
    stdout, stderr = (b.decode('utf-8', errors='backslashreplace') for b in (p.stdout, p.stderr))
    (cwd / 'stdout').write_text(stdout)
    (cwd / 'stderr').write_text(stderr)
    summaries = list(summary_pattern.finditer(stdout))
    failures = list(dict.fromkeys(failure_pattern.findall(stdout)))
    counts = dict(zip(('total', 'passed', 'skipped', 'failed'), map(int, summaries[-1].groups()))) if summaries else None
    outcome = 'timeout' if p.returncode in (124, 137) else 'ran' if counts else 'no summary'
    return dict(row, outcome=outcome, status=p.returncode, counts=counts, failedTests=failures,
                firstError=stderr.splitlines()[0] if stderr else '')


with concurrent.futures.ThreadPoolExecutor(max_workers=3) as pool:
    futures = (pool.submit(run_one, pin, stem, backend) for pin in pins for stem in stems for backend in ('C', 'TclVM'))
    for result in concurrent.futures.as_completed(futures):
        print(json.dumps(result.result()), flush=True)

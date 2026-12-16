#!/usr/bin/env python3
"""Copy the exact ensemble audit fixtures and replay them on the verified pins."""

import hashlib
import json
import os
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parent
pins = Path(os.environ['TCL_LSP_TCL_BIN_DIR'])
audit_dir = root.parents[3]
audit_head = '2b8cbf45828fe6d459bcd19607a091d7ee386bb0'
audit_fixtures = 'notes/2611/group14'
versions = {'8.5': '8.5.19', '8.6': '8.6.18', '9.0': '9.0.5', '9.1': '9.1.0'}
# Case root, audit fixture paths relative to group14, stdout or missing subcommand.
cases = [
    ('C202/export', ('train/xf/a.tcl', 'train/xf/b.tcl'), b'w\n', None),
    ('C202/export-renamed', ('train/xf/a-renamed.tcl', 'train/xf/b-renamed.tcl'), b'', 'job'),
    ('C202/map', ('train/xfmap/a.tcl', 'train/xfmap/b.tcl'), b'w\n', None),
    ('C203/original', ('train/loadorder.tcl',), b'w\n', None),
    ('C203/renamed', ('train/loadorder-renamed.tcl',), b'', 'job'),
    ('C209/original', ('codex2/ctl.tcl',), b'1\n', None),
    ('C209/proc-renamed', ('codex2/ctl-procrenamed.tcl',), b'', 'work'),
    ('C209/both-renamed', ('codex2/ctl-job.tcl',), b'', 'job'),
    ('C209/global-control', ('codex2/gc.tcl',), b'1\n', None),
    ('C209/global-control-renamed', ('codex2/gc-job.tcl',), b'', 'job'),
    ('C209/body-export', ('codex2/test.tcl',), b'1\n', None),
    ('C209/body-export-renamed', ('codex2/test-job.tcl',), b'1\n', None),
    ('C209/global-body-export', ('codex2/g.tcl',), b'1\n', None),
    ('C209/global-body-export-renamed', ('codex2/g-job.tcl',), b'1\n', None),
    ('C210/original', ('codex3/reset.tcl',), b'1\n', None),
    ('C210/renamed', ('codex3/reset-renamed.tcl',), b'', 'job'),
    ('C210/control', ('codex3/control.tcl',), b'1\n', None),
]

def git_read(path):
    return subprocess.check_output(['git', '-C', audit_dir, 'show', f'{audit_head}:{path}'])


def run(case_dirs):
    env = os.environ.copy()
    env.pop('TCL_LIBRARY', None)
    results = []
    for release, patchlevel in versions.items():
        shell = pins / f'tclsh{release}'
        info = subprocess.run([shell], input=b'puts [info patchlevel]\n', env=env,
                              capture_output=True, check=True)
        assert info.stdout == (patchlevel + '\n').encode() and info.stderr == b'', info
        for case, (case_dir, programs, expected_stdout, missing) in case_dirs.items():
            args = [shell, *programs] if len(programs) == 1 else [shell, driver, *programs]
            result = subprocess.run(args, cwd=case_dir, env=env, capture_output=True)
            result_dir = root / 'captures' / case
            result_dir.mkdir(parents=True, exist_ok=True)
            for ext, raw in [('stdout', result.stdout), ('stderr', result.stderr),
                             ('status', f'{result.returncode}\n'.encode())]:
                (result_dir / f'tcl{patchlevel}.{ext}').write_bytes(raw)
            first_line = result.stderr.decode().splitlines()[:1]
            results.append({'case': case, 'patchlevel': patchlevel, 'cwd': str(case_dir),
                            'command': list(map(str, args)), 'status': result.returncode,
                            'stdout': result.stdout.decode(), 'stderr_first_line': ''.join(first_line)})
            assert result.stdout == expected_stdout, (patchlevel, case, result)
            if missing is None:
                assert result.returncode == 0 and result.stderr == b'', (patchlevel, case, result)
            else:
                expected = f'unknown subcommand "{missing}": namespace ::tool does not export any commands'
                assert result.returncode == 1 and first_line == [expected], (patchlevel, case, result)
    return results


findings = json.loads(git_read('findings.json'))
selected = {'C202', 'C203', 'C209', 'C210'}
(root / 'audit-findings.json').write_text(json.dumps(
    [finding for finding in findings if finding['key'] in selected], indent=2) + '\n')
driver = root / 'source-ordered.tcl'
driver.write_text('foreach path $argv {\n    source $path\n}\n')
provenance = []
case_dirs = {}
for case, originals, expected_stdout, missing in cases:
    case_dir = root / 'fixtures' / case
    case_dir.mkdir(parents=True, exist_ok=True)
    programs = []
    for original in originals:
        audit_path = f'{audit_fixtures}/{original}'
        data = git_read(audit_path)
        filename = Path(original).name
        dest = case_dir / filename
        dest.write_bytes(data)
        programs.append(filename)
        provenance.append({'fixture': str(dest.relative_to(root)), 'audit_path': audit_path,
                           'audit_head': audit_head, 'sha256': hashlib.sha256(data).hexdigest()})
    case_dirs[case] = case_dir, programs, expected_stdout, missing
(root / 'fixtures.json').write_text(json.dumps(provenance, indent=2) + '\n')
results = run(case_dirs)
(root / 'native-results.json').write_text(json.dumps(results, indent=2) + '\n')
print(f'Verified {len(results)} native runs ({len(cases)} cases × {len(versions)} pinned releases)')

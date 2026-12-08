"""Replay the product regression through tcl opt and the pinned Tcl shells."""

import argparse
import hashlib
import json
import re
import subprocess
import tempfile
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('checkout', type=Path)
parser.add_argument('references', type=Path)
args = parser.parse_args()
cli = args.checkout.resolve() / 'target/debug/tcl'
references = args.references.resolve()
result_script = Path(__file__).with_name('result.tcl').resolve()
tests = args.checkout / 'rust/tcl-cli/tests/value_transfers_cli.rs'
regression = tests.read_text().split('fn opt_preserves_procedure_binding_at_each_call()', 1)[1]
case_list = regression.split('let cases = [', 1)[1].split('\n    ];', 1)[0]
quoted = r'("(?:[^"\\]|\\.)*")'
cases = [tuple(map(json.loads, fields)) for fields in re.findall(
    rf'\(\s*{quoted},\s*{quoted},\s*{quoted},\s*(?:None|Some\("[^"]+"\)),', case_list
)]
if len(cases) != case_list.count('\n        ('):
    raise ValueError('Unable to read every CLI regression fixture')


def run(*command):
    process = subprocess.run(command, text=True, capture_output=True, check=False, timeout=60)
    return {'exit': process.returncode, 'stdout': process.stdout, 'stderr': process.stderr}


rows = []
with tempfile.TemporaryDirectory(prefix='tcl-2398-replay-') as temporary:
    original = Path(temporary) / 'original.tcl'
    optimised = Path(temporary) / 'optimised.tcl'
    for release in ('8.4', '8.5', '8.6', '9.0', '9.1'):
        tclsh = references / f'tclsh{release}'
        version = subprocess.run([tclsh], input='puts [info patchlevel]\n', text=True,
                                 capture_output=True, check=True).stdout.strip()
        local_registry = ('local registry command before global procedure',
                          Path(__file__).with_name('local-registry.tcl').read_text(),
                          'SHADOW\n' if release == '8.4' else '42\n')
        for case, source, expected in [*cases, local_registry]:
            original.write_text(source)
            opt = run(cli, 'opt', '--profile', 'full', '--dialect', f'tcl{release}', original)
            optimised.write_text(opt['stdout'])
            before, after = (run(tclsh, script) for script in (original, optimised))
            result_before, result_after = (run(tclsh, result_script, script)
                                          for script in (original, optimised))
            matches = (opt['exit'] == 0 and not opt['stderr']
                       and before == after == {'exit': 0, 'stdout': expected, 'stderr': ''}
                       and result_before == result_after
                       and result_before['exit'] == 0 and not result_before['stderr'])
            rows.append({'case': case, 'tcl': version, 'matches': matches,
                         'original': before, 'optimised': after,
                         'sourced_original': result_before, 'sourced_optimised': result_after,
                         'opt_status': opt['exit'], 'opt_stderr': opt['stderr']})

with cli.open('rb') as binary:
    sha256 = hashlib.file_digest(binary, 'sha256').hexdigest()
print(json.dumps({'binary': str(cli), 'sha256': sha256,
                  'comparisons': rows}, indent=2))
raise SystemExit(0 if rows and all(row['matches'] for row in rows) else 1)

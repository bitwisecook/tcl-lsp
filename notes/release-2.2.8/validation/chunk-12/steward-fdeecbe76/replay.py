import json
import os
from pathlib import Path
import subprocess
import sys

out = Path(__file__).resolve().parent
audit = out.parent / 'steward-audit/notes'
worktree = out.parent / 'chunk12-validation-rust'
target = worktree / 'target/debug'
reference = out.parent / 'steward-rust/.reference-bin'
pins = {'8.4': '8.4.20', '8.5': '8.5.19', '8.6': '8.6.18', '9.0': '9.0.5', '9.1': '9.1.0'}
engines = {'TclVM': target / 'tclvm', 'standalone': target / 'examples/run_script'}
env = dict(os.environ, LC_ALL='C.UTF-8', LANG='C.UTF-8')
env.pop('TCL_LIBRARY', None)
fixtures = [('C54', path) for path in sorted((audit / '2160/c54-completion').glob('*.tcl'))]
fixtures.append(('C206', audit / '2997/chunk-12/channel-output-bytes.tcl'))
expected_outputs = {'output-cp1252.bin', 'output-ebcdic.bin', 'output-ascii.bin', 'output-iso8859-1.bin'}


def execute(argv, run_dir, stdin=None):
    done = subprocess.run(argv, cwd=run_dir, env=env, input=stdin, capture_output=True, timeout=30)
    return {'argv': list(map(str, argv)), 'status': done.returncode,
            'stdout_hex': done.stdout.hex(), 'stderr_hex': done.stderr.hex(),
            'stdout': done.stdout.decode('utf-8', errors='backslashreplace'),
            'stderr': done.stderr.decode('utf-8', errors='backslashreplace')}


def fixture_run(argv, run_dir, finding):
    run_dir.mkdir(parents=True)
    result = execute(argv, run_dir)
    if finding == 'C206':
        result['files'] = {path.name: path.read_bytes().hex() for path in sorted(run_dir.glob('output-*.bin'))}
    return result


def compare(expected, actual, finding):
    if finding == 'C206' and (set(expected['files']) != expected_outputs or expected['status'] != 0):
        raise RuntimeError(f'Invalid native output: {expected}')
    return all(value == actual[field] for field, value in expected.items() if field != 'argv')


def main():
    matches = 0
    comparisons = 0
    selected = sys.argv[1:] or list(engines)
    for line, patchlevel in pins.items():
        tclsh = reference / f'tclsh{line}'
        verify = execute([tclsh], worktree, b'puts [info patchlevel]\n')
        if [verify['status'], verify['stdout'], verify['stderr']] != [0, patchlevel + '\n', '']:
            raise RuntimeError(f'Wrong reference interpreter: {verify}')
        for finding, script in fixtures:
            case = out / ('runs-' + '-'.join(selected)) / patchlevel / script.stem
            expected = fixture_run([tclsh, script], case / 'native', finding)
            for name in selected:
                command = [engines[name], '--tcl-version', line, script]
                actual = fixture_run(command, case / name, finding)
                passed = compare(expected, actual, finding)
                print(json.dumps({'finding': finding, 'pin': patchlevel, 'case': script.name,
                                  'engine': name, 'match': passed,
                                  'expected': expected, 'actual': actual}, ensure_ascii=False))
                matches += passed
                comparisons += 1
    print(f'{matches}/{comparisons} comparisons matched', file=sys.stderr)
    return matches != comparisons


if __name__ == '__main__':
    sys.exit(main())

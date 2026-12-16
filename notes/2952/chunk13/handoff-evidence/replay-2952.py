import argparse
from pathlib import Path
import subprocess

parser = argparse.ArgumentParser()
parser.add_argument('tclvm', type=Path)
parser.add_argument('--reference', type=Path, default=Path('/workspace/tcl-lsp-chunk-13-native/tmp/reference-bin'))
parser.add_argument('--audit', type=Path, default=Path('/workspace/tcl-lsp-chunk-13-audit'))
args = parser.parse_args()
product = args.tclvm.resolve()
reference = args.reference.resolve()
audit = args.audit.resolve()
control_dir = audit / 'notes/2952/chunk13'
fixtures = [audit / 'notes/2822/follow-up/computed-return.tcl', control_dir / 'computed-return-controls.tcl']
failures = 0
for version in ('8.4', '8.5', '8.6', '9.0', '9.1'):
    for script in fixtures:
        for mode, argv in [('exec', [script]), ('source', [control_dir / 'source-result.tcl', script])]:
            native = subprocess.run([reference / f'tclsh{version}', *argv], capture_output=True)
            result = subprocess.run([product, '--tcl-version', version, *argv], capture_output=True)
            match = (native.returncode, native.stdout, native.stderr) == (result.returncode, result.stdout, result.stderr)
            print(f'TclVM {version} {script.stem} {mode}: {"match" if match else "differs"}')
            print(f'exit: {result.returncode}\nstdout: {result.stdout!r}\nstderr: {result.stderr!r}')
            if not match:
                print(f'tclsh exit: {native.returncode}\ntclsh stdout: {native.stdout!r}\ntclsh stderr: {native.stderr!r}')
                failures += 1
print(f'{20 - failures}/20 comparisons matched')
raise SystemExit(bool(failures))

import argparse
import difflib
from pathlib import Path
import subprocess


RELEASES = ('8.4', '8.5', '8.6', '9.0', '9.1')
NOTES = Path(__file__).resolve().parents[2]
CASES = {
    '3009': (
        'c129-return-error',
        'c133-earlier-word-format',
        'c133-earlier-word-value',
        'c133-read-trace-put',
        'c133-read-trace-stringcat',
        'c133-read-trace-value',
        'c166-eval-in-proc',
        'c166-eval-top-level',
        'c166-procedure',
        'c166-top-level-while',
        'c166-top-level',
        'c133-top-level-compound',
        'c133-top-level-value',
    ),
    '2545': (
        'list-expand-concat',
        'list-expand-second',
        'list-expand-proc-first',
        'list-expand-proc-second',
        'list-expand-valid',
        'expansion-order',
    ),
    'C89': ('release-availability', 'c89-finally-guards', 'c89-test-first'),
}


def compare(native, product, profile, fixture):
    oracle = subprocess.run([native, fixture], capture_output=True, timeout=30)
    observed = subprocess.run(
        [product, '--tcl-version', profile, fixture], capture_output=True, timeout=30
    )
    match = (
        oracle.returncode == observed.returncode
        and oracle.stdout == observed.stdout
        and oracle.stderr == observed.stderr
    )
    print(
        f'{fixture.name} Tcl {profile} native={oracle.returncode} '
        f'product={observed.returncode} {"MATCH" if match else "DIFFER"}',
        flush=True,
    )
    if not match:
        for stream in ('stdout', 'stderr'):
            diff = difflib.unified_diff(
                getattr(oracle, stream).decode(errors='replace').splitlines(keepends=True),
                getattr(observed, stream).decode(errors='replace').splitlines(keepends=True),
                f'tclsh/{stream}',
                f'tclvm/{stream}',
            )
            print(''.join(diff), end='', flush=True)
    return match


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('scope', choices=CASES)
    parser.add_argument('tclvm', type=Path)
    parser.add_argument('--reference', type=Path, required=True)
    options = parser.parse_args()
    fixtures = NOTES / options.scope / 'chunk13'
    product = options.tclvm.resolve()
    reference = options.reference.resolve()
    outcomes = []
    for name in CASES[options.scope]:
        profiles = RELEASES
        if options.scope == 'C89' and name != 'release-availability':
            profiles = profiles[2:]
        for profile in profiles:
            native = reference / f'tclsh{profile}'
            outcomes.append(compare(native, product, profile, fixtures / f'{name}.tcl'))
    print(f'{sum(outcomes)}/{len(outcomes)} matched')
    return not all(outcomes)


if __name__ == '__main__':
    raise SystemExit(main())

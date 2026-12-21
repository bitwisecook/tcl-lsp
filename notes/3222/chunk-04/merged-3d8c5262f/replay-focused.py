"""Replay the two CLI regression programs with stdout, stderr and source results."""
import argparse
import json
from pathlib import Path
import re
import sys
from tempfile import TemporaryDirectory

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('worktree', type=Path)
parser.add_argument('audit_root', type=Path)
parser.add_argument('tcl_bin', type=Path)
parser.add_argument('output', type=Path)
args = parser.parse_args()
sys.path.insert(0, str(args.audit_root / 'notes/3222/chunk-03-baseline'))
from replay import RELEASES, execute, outcome, run

cases = [
    ('forwarding_an_increment_operand_preserves_native_dispatch', '8.4', ['--profile', 'full']),
    ('interpolating_an_increment_under_a_namespace_local_rename_preserves_dispatch',
     '9.0', ['--profile', 'off', '--enable', 'O100']),
]
binary = args.worktree / 'target/debug/tcl'
test_file = args.worktree / 'rust/tcl-cli/tests/value_transfers_cli_witnesses.rs'
source = test_file.read_text()
rows = []
with TemporaryDirectory(dir=args.output.parent) as temp:
    root = Path(temp)
    fixture = root / 'program.tcl'
    wrapper = root / 'source-result.tcl'
    wrapper.write_text('set code [catch {source [lindex $argv 0]} result]\n'
                       'puts [list SOURCE_RESULT $code $result]\nexit $code\n')
    for case, first_series, options in cases:
        program = re.search(r'fn ' + case + r'\(\) \{\s*let program = r#"(.*?)"#;', source, re.S)[1]
        for series, version in RELEASES.items():
            if series < first_series:
                continue
            shell = args.tcl_bin / f'tclsh{series}'
            assert run([shell], stdin=b'puts [info patchlevel]\n').stdout.strip().decode() == version
            fixture.write_text(program)
            native = execute(shell, fixture, wrapper)
            for dialect in (f'tcl{series}', 'tcl'):
                fixture.write_text(program)
                opt = run([binary, 'opt', *options, '--dialect', dialect, fixture], cwd=root)
                assert opt.returncode == 0, (case, dialect, outcome(opt))
                fixture.write_bytes(opt.stdout)
                rewritten = execute(shell, fixture, wrapper)
                rows.append(dict(case=case, tcl=version, dialect=dialect, original=native,
                                 rewrite=rewritten, matches=native == rewritten))
args.output.write_text(''.join(json.dumps(row) + '\n' for row in rows))
assert len(rows) == 14 and all(row['matches'] for row in rows)
print(f'{len(rows)}/{len(rows)} focused native comparisons matched')

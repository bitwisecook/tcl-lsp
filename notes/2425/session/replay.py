from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path('/workspace/tcl-lsp')
HERE = Path(__file__).resolve().parent
REFERENCE = Path('/tmp/tcl-since-225/2189/review/ref-bin-9.0.5')
SOURCES = Path('/tmp/tcl-since-225/2425')


def run(argv: list[str | Path], env: dict[str, str]) -> dict[str, str | int]:
    result = subprocess.run(argv, cwd=HERE, env=env, capture_output=True, timeout=120, check=False)
    return {'status': result.returncode, 'stdout': result.stdout.decode(), 'stderr': result.stderr.decode()}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument('stage', choices=['red', 'green'])
    parser.add_argument('binary', type=Path)
    args = parser.parse_args()
    sys.path.insert(0, str(ROOT / '.claude/skills/tcl-probe'))
    import tcl_probe

    binary = args.binary.resolve(strict=True)
    info = tcl_probe.binary_info(binary, tcl_probe.newest_source(ROOT))
    tcl_probe.check_fresh([info], True)
    with binary.open('rb') as handle:
        info['sha256'] = hashlib.file_digest(handle, 'sha256').hexdigest()
    env = os.environ.copy() | {'XDG_CONFIG_HOME': str(HERE / 'absent-config')}
    fixtures = {'exact': 'puts "x[string length {a]b}]y"\n',
             'bare-match': 'puts [string match -nocase {a]€} {€a}]\n',
             'bare-length': 'puts [string length {a]€}]\n',
             'guards': (SOURCES / 'regression.tcl').read_text(),
             'variable-name': 'set {x[string length abc]} [info patchlevel]\nputs "v=${x[string length abc]}"\n',
             'literal-quote': 'puts a"x[string length abc]y\n',
             'adjacent-bare': 'puts [string length abc][string length xyz]\n',
             'bare-final-sub': 'puts x[string length abc]\n',
             'literal-dollar': 'puts "$[string length abc]"\n',
             'colon-dollar': 'puts "$:[string toupper :bar]"\n',
             'empty-result': 'puts "\\x[string range abc 2 1]3"\n',
             'trailing-backslash': 'puts a[string length abc]\\'}
    expected_verdict: dict[str, bool] = {}
    with (HERE / f'{args.stage}-product.jsonl').open('w') as receipts:
        print(json.dumps({'binary': info}), file=receipts)
        for release in ['8.4', '8.5', '8.6', '9.0.4', '9.0', '9.1']:
            oracle_env = env.copy()
            oracle = REFERENCE / f'tclsh{release}'
            dialect = release
            if release == '9.0.4':
                dialect = '9.0'
                oracle = ROOT / 'tmp/tcl9.0.4/unix/tclsh'
                oracle_env['TCL_LIBRARY'] = str(ROOT / 'tmp/tcl9.0.4/library')
            version_file = HERE / 'patchlevel.tcl'
            version_file.write_text('puts [info patchlevel]\n')
            version = run([oracle, version_file], oracle_env)
            assert version['status'] == 0 and str(version['stdout']).startswith(release), version
            for name, source in fixtures.items():
                original = HERE / f'{name}.tcl'
                original.write_text(source)
                transformed = HERE / f'{args.stage}-{name}-{release}.tcl'
                command = [binary, 'opt', '--profile', 'full', '--dialect', f'tcl{dialect}', '--output',
                           transformed, original]
                tool = run(command, env)
                assert tool['status'] == 0, tool
                before = run([oracle, original], oracle_env)
                after = run([oracle, transformed], oracle_env)
                assert before['status'] == 0 and not before['stderr'], before
                equal = before == after
                print(f'{release}\t{name}\t{before["status"]}\t{after["status"]}\t{equal}')
                record = {'version': str(version['stdout']).strip(), 'case': name,
                          'commands': [list(map(str, command)), [str(oracle), str(original)],
                                       [str(oracle), str(transformed)]],
                          'before': before, 'tool': tool, 'after': after,
                          'transformed': transformed.read_text(), 'equal': equal}
                print(json.dumps(record, ensure_ascii=False), file=receipts)
                if args.stage == 'green':
                    expected_verdict[f'{release}/{name}'] = equal
                elif release in ['8.6', '9.0.4', '9.0'] and name in ['exact', 'guards']:
                    expected_verdict[f'{release}/{name}'] = not equal
    failures = [case for case, success in expected_verdict.items() if not success]
    if failures:
        print('Unexpected comparisons:', ', '.join(failures), file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    raise SystemExit(main())

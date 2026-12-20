from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

out = Path(__file__).resolve().parent
repo = out.parent / 'steward-rust'
notes = out.parent / 'steward-audit/notes'
bin_dir = repo / 'target/debug'
probe = repo / '.claude/skills/tcl-probe/tcl_probe.py'
pins = {'8.4': '8.4.20', '8.5': '8.5.19', '8.6': '8.6.18', '9.0': '9.0.5', '9.1': '9.1.0'}
sources = {
    'exact': '2555/exact.tcl', 'tcl84': '2555/tcl84.tcl', 'sub': 'c140/sub.tcl',
    'top': 'c140/top.tcl', 'hooks': 'c180/hooks.tcl',
}
env = dict(os.environ, LC_ALL='C.UTF-8', LANG='C.UTF-8')
env.pop('TCL_LIBRARY', None)

# CLI 1-based positions transcribed from the merged receipts.
reference = {
    'sub': {'W101': '2:10 3:17 4:17 5:10', 'W105': '2:10 3:17 4:17 5:10 6:22 7:17', 'W301': '6:22'},
    'top': {'W101': '11:17 12:23 13:19', 'W105': '2:11 3:18 4:17 5:10 6:13 7:17 8:25 9:22 12:23 13:19', 'W301': '9:22'},
    'hooks': {'W105': '2:12 3:20 4:15 5:14 6:8 8:15 9:12 10:17 11:19 12:27 13:22 14:21 15:15 16:22 17:19 18:24', 'W301': '9:12 17:19'},
}


def run(argv, cwd, stdin=None):
    p = subprocess.run(argv, cwd=cwd, env=env, input=stdin, capture_output=True, timeout=70)
    return {'argv': list(map(str, argv)), 'exit': p.returncode,
            'stdout': p.stdout.decode(), 'stderr': p.stderr.decode()}


def rows(mapping):
    return sorted((code, *map(int, position.split(':'))) for code, positions in mapping.items()
                  for position in positions.split())


def product(case, profile, frontend):
    fixture = out / 'fixtures' / case / Path(sources[case]).name
    args = [sys.executable, probe]
    if frontend == 'cli':
        args += ['diag', fixture, '--tcl-bin', bin_dir / 'tcl', '--dialect', profile, '--show-suppressed']
    else:
        args += ['lsp', 'diagnostics', fixture, '--server-bin', bin_dir / 'tcl-lsp-server',
                 '--language-id', 'tcl' if profile == 'auto' else profile, '--settle']
    args += ['--require-fresh', '--json']
    receipt = run(args, repo)
    output = out / 'product' / f'{case}-{profile}-{frontend}.json'
    output.write_text(receipt['stdout'])
    output.with_suffix('.command.json').write_text(json.dumps({k: v for k, v in receipt.items() if k != 'stdout'}))
    if receipt['exit'] != 0:
        raise RuntimeError((case, profile, frontend, receipt['stderr'], receipt['stdout']))
    data = json.loads(receipt['stdout'])
    if data['binary']['stale']:
        raise RuntimeError(f'Stale binary in {output}')
    if frontend == 'lsp' and data['result']['publish'] != 'settled':
        raise RuntimeError(f'Unsettled diagnostics in {output}')
    if case in {'exact', 'tcl84'}:
        codes = {'T100', 'W103', 'W313'}
        expected = rows({'W313': '7:12', **({'T100': '8:1', 'W103': '8:18'} if profile == 'tcl8.4' else {})}
                        if case == 'exact' else {'T100': '3:1', 'W103': '3:13'})
    else:
        codes = {'W105', 'W101', 'W301'}
        expected = rows(reference[case])
    all_rows = data['diagnostics'] if frontend == 'cli' else data['result']['diagnostics']
    active = sorted((row['code'], row['line1'], row['col1']) for row in all_rows if not row.get('suppressed'))
    seen = [row for row in active if row[0] in codes]
    return {'case': case, 'profile': profile, 'frontend': frontend,
            'expected': expected, 'active': active, 'seen': seen, 'match': seen == expected}


def native():
    for line, patch in pins.items():
        shell = repo / f'.reference-bin/tclsh{line}'
        pin = run([shell], repo, b'puts [info patchlevel]\n')
        assert (pin['exit'], pin['stdout'], pin['stderr']) == (0, patch + '\n', '')
        for mode in ('default', 'argument'):
            folder = out / 'native' / patch / mode
            folder.mkdir(parents=True, exist_ok=True)
            script = folder / 'exact.tcl'
            shutil.copyfile(notes / sources['exact'], script)
            target = folder / ('grill' if mode == 'default' else 'explicit')
            result = run([shell, script, *([target] if mode == 'argument' else [])], folder)
            result['file_hex'] = (target / 'foo_bar.txt').read_bytes().hex()
            result['match'] = (result['exit'], result['stdout'], result['stderr'], result['file_hex']) == (0, '', '', '666f6f206261720a')
            yield {'case': 'exact', 'pin': patch, 'mode': mode, **result}
        local = out / 'native' / patch
        for case in ('sub', 'top', 'hooks'):
            result = run([shell, notes / sources[case]], local)
            result['match'] = (result['exit'], result['stdout'], result['stderr']) == (0, '', '')
            yield {'case': case, 'pin': patch, 'mode': 'exact fixture load', **result}
        source = b'set value {two words}\nputs [eval [list list $value]]\nputs [catch [list set sample $value] result]\nputs $result\n'
        expected = '{two words}\n0\ntwo words\n'
        if line != '8.4':
            source += b'puts [apply [list {} [list list $value]]]\n'
            expected += '{two words}\n'
        result = run([shell], local, source)
        result['stdin'] = source.decode()
        result['expected_stdout'] = expected
        result['match'] = (result['exit'], result['stdout'], result['stderr']) == (0, expected, '')
        yield {'case': 'benign list/catch/apply controls', 'pin': patch, **result}


def main():
    (out / 'product').mkdir(exist_ok=True)
    metadata = {'head': run(['git', 'rev-parse', 'HEAD'], repo)['stdout'].strip(), 'binaries': {}}
    assert metadata['head'] == 'fdeecbe762a4981629f829de5ce46744e757602c'
    assert not run(['git', 'status', '--porcelain', '--untracked-files=no'], repo)['stdout']
    for label in ('tcl', 'tcl-lsp-server'):
        binary = bin_dir / label
        with binary.open('rb') as handle:
            metadata['binaries'][str(binary)] = hashlib.file_digest(handle, 'sha256').hexdigest()
    (out / 'provenance.json').write_text(json.dumps(metadata, indent=2) + '\n')
    for case, rel in sources.items():
        folder = out / 'fixtures' / case
        folder.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(notes / rel, folder / Path(rel).name)
    matrix = [(case, profile, frontend) for case in sources
              for profile in (['auto'] if case == 'tcl84' else ['auto', *[f'tcl{x}' for x in pins]])
              for frontend in ('cli', 'lsp')]
    with ThreadPoolExecutor(max_workers=5) as pool:
        products = list(pool.map(lambda items: product(*items), matrix))
    native_rows = list(native())
    for name, records in [('product-results', products), ('native-results', native_rows)]:
        (out / f'{name}.jsonl').write_text(''.join(json.dumps(row) + '\n' for row in records))
        print(name, Counter(row['match'] for row in records))


if __name__ == '__main__':
    main()

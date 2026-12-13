import argparse
import csv
import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import subprocess
import sys


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('products', type=Path)
    parser.add_argument('interpreters', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    fixtures = Path(__file__).resolve().parent
    products = args.products.resolve()
    interpreters = args.interpreters.resolve()
    probe = Path('.claude/skills/tcl-probe/tcl_probe.py').resolve()

    native_results = json.loads((fixtures / 'tcl-results.json').read_text())
    with (fixtures / 'candidate.tsv').open(newline='') as evidence:
        rows = list(csv.DictReader(evidence, delimiter='\t'))

    def locations(entries, suffix):
        return ', '.join(
            f'{entry[f"line{suffix}"]}:{entry[f"col{suffix}"]}'
            for entry in entries if entry['code'] == 'W140' and not entry.get('suppressed')
        ) or 'quiet'

    def compare(row):
        case, release = row['case'], row['tcl']
        path = fixtures / f'{case}.tcl'
        tcl = subprocess.run(
            [interpreters / f'tclsh{release}', path.name], cwd=fixtures,
            stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=30,
        )
        native = dict(code=tcl.returncode, stdout=tcl.stdout, stderr=tcl.stderr)
        command = [sys.executable, probe]
        cli = json.loads(subprocess.check_output([
            *command, 'diag', path, '--tcl-bin', products / 'tcl',
            '--dialect', f'tcl{release}', '--show-suppressed', '--require-fresh', '--json',
        ], text=True, timeout=90))
        lsp = json.loads(subprocess.check_output([
            *command, 'lsp', 'diagnostics', path, '--server-bin', products / 'tcl-lsp-server',
            '--language-id', f'tcl{release}', '--settle', '--require-fresh', '--json',
        ], text=True, timeout=90))['result']
        assert lsp['publish'] == 'settled', (case, release)
        cli_locs = locations(cli['diagnostics'], 1)
        lsp_locs = locations(lsp['diagnostics'], 0)
        expected = native_results[case][release]
        assert native == expected, (case, release, expected, native)
        assert (cli_locs, lsp_locs) == (row['CLI 1-based'], row['settled LSP 0-based']), (
            case, release, cli_locs, lsp_locs, row,
        )
        return dict(case=case, release=release, native=native, cli=cli_locs, lsp=lsp_locs,
                    matches_tcl=(cli_locs == 'quiet') == (tcl.returncode == 0))

    with ThreadPoolExecutor(max_workers=3) as workers:
        comparisons = list(workers.map(compare, rows))
    matched = sum(item['matches_tcl'] for item in comparisons)
    assert len(comparisons) == 45 and matched == 30
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(comparisons, indent=2) + '\n')
    print(f'{len(comparisons)} saved cases reproduced, including {matched} Tcl matches and '
          f'{len(comparisons) - matched} C223 comparisons')


if __name__ == '__main__':
    main()

#!/usr/bin/env bash
set -euo pipefail

worktree=$(realpath "$1")
receipt_dir=$(realpath -m "$2")
script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
fixture_root="$script_dir/../../nested-existence-query"
if [[ -n ${TCL_LSP_TCL_BIN_DIR:-} ]]; then
    export PATH="$TCL_LSP_TCL_BIN_DIR:$PATH"
fi
cd "$worktree"
source scripts/dev/agent-build-env.sh
probe=.claude/skills/tcl-probe/tcl_probe.py
mkdir -p "$receipt_dir/fixtures"
cp "$fixture_root/control.tcl" "$fixture_root/paired-native/value-read.tcl" "$receipt_dir/fixtures/"
sed 's/\[info exists missing\]/[info exists missing] $missing/' "$fixture_root/control.tcl" > "$receipt_dir/fixtures/mixed.tcl"
python3 "$probe" diag "$receipt_dir/fixtures/"{control,value-read,mixed}.tcl \
    --tcl-bin "$CARGO_TARGET_DIR/debug/tcl" --require-fresh --json --show-suppressed --code W210 \
    --dialect tcl8.4 --dialect tcl8.5 --dialect tcl8.6 --dialect tcl9.0 --dialect tcl9.1 > "$receipt_dir/cli.json"
for fixture in control value-read mixed; do
    python3 "$probe" lsp diagnostics "$receipt_dir/fixtures/$fixture.tcl" \
        --server-bin "$CARGO_TARGET_DIR/debug/tcl-lsp-server" --language-id tcl8.6 --settle --json --require-fresh \
        > "$receipt_dir/$fixture-lsp.json"
done
python3 - "$receipt_dir" <<'PYTHON'
import json
from collections import Counter
from pathlib import Path
import subprocess
import sys

root = Path(sys.argv[1])
anchors = {'control': [], 'value-read': [(2, 16)], 'mixed': [(2, 38)]}
patchlevels = ('8.4.20', '8.5.19', '8.6.18', '9.0.5', '9.1.0')
release = {patchlevel: patchlevel.rsplit('.', 1)[0] for patchlevel in patchlevels}
cli = json.loads((root / 'cli.json').read_text())
assert not cli['binary']['stale']
assert all(not row['suppressed'] and "'missing'" in row['message'] for row in cli['diagnostics'])
actual = Counter((Path(row['file']).stem, row['dialect'], row['line1'], row['col1']) for row in cli['diagnostics'])
expected = Counter((fixture, 'tcl' + dialect, line, column) for fixture, positions in anchors.items()
                   for dialect in release.values() for line, column in positions)
assert actual == expected, (actual, expected)
for fixture, positions in anchors.items():
    lsp = json.loads((root / f'{fixture}-lsp.json').read_text())
    assert not lsp['binary']['stale'] and lsp['result']['publish'] == 'settled', fixture
    rows = [row for row in lsp['result']['diagnostics'] if row['code'] == 'W210']
    assert all("'missing'" in row['message'] for row in rows), rows
    assert [(row['line1'], row['col1']) for row in rows] == positions, rows
    for patchlevel, dialect in release.items():
        shell = f'tclsh{dialect}'
        version = subprocess.run([shell], input='puts [info patchlevel]\n', capture_output=True, text=True, check=True, timeout=6)
        assert version.stdout.strip() == patchlevel, version.stdout
        run = subprocess.run([shell, root / 'fixtures' / f'{fixture}.tcl'], capture_output=True, text=True, timeout=6)
        (root / f'{fixture}-{patchlevel}.stdout').write_text(run.stdout)
        (root / f'{fixture}-{patchlevel}.stderr').write_text(run.stderr)
        (root / f'{fixture}-{patchlevel}.status').write_text(f'{run.returncode}\n')
        if fixture == 'control':
            assert (run.returncode, run.stdout, run.stderr) == (0, '0\n', ''), run
        else:
            assert run.returncode == 1 and run.stdout == '', run
            assert run.stderr.splitlines()[0] == 'can\'t read "missing": no such variable', run.stderr
print('15 pinned native cases, 15 fresh CLI cases and 3 settled Tcl 8.6 LSP cases matched.')
PYTHON

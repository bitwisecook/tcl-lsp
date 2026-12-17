#!/usr/bin/env bash
set -euo pipefail
worktree=$1
target=$2
fixtures=$3
output=$4
cd "$worktree"
mkdir -p "$output"
cp "$fixtures/"{computed-loop,computed-loop-early,computed-loop-empty,literal-loop-empty}.test "$output/"
probe=.claude/skills/tcl-probe/tcl_probe.py
for pin in 8.4 8.5 8.6 9.0 9.1; do
    shell="$TCL_LSP_TCL_BIN_DIR/tclsh$pin"
    printf 'puts [info patchlevel]\n' | "$shell" >"$output/$pin.version"
    cmp "$fixtures/$pin.version" "$output/$pin.version"
    for fixture in computed-loop computed-loop-early computed-loop-empty literal-loop-empty; do
        "$shell" "$output/$fixture.test" >"$output/$pin-$fixture.stdout" 2>"$output/$pin-$fixture.stderr"
        cmp "$fixtures/$pin-$fixture.stdout" "$output/$pin-$fixture.stdout"
        cmp "$fixtures/$pin-$fixture.stderr" "$output/$pin-$fixture.stderr"
    done
done
python3 "$probe" diag --json --require-fresh --show-suppressed --code W210 --tcl-bin "$target/debug/tcl" \
    --dialect tcl8.4 --dialect tcl8.5 --dialect tcl8.6 --dialect tcl9.0 --dialect tcl9.1 "$output/"*.test >"$output/cli.json"
for fixture in computed-loop computed-loop-early computed-loop-empty literal-loop-empty; do
    python3 "$probe" lsp diagnostics "$output/$fixture.test" --server-bin "$target/debug/tcl-lsp-server" \
        --language-id tcl8.6 --settle --require-fresh --json >"$output/$fixture-lsp.json"
done
python3 - "$output" <<'PY'
import json
from pathlib import Path
import sys

root = Path(sys.argv[1])
profiles = ('tcl8.4', 'tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1')
expected = {
    'computed-loop': [],
    'computed-loop-early': [(5, 10)],
    'computed-loop-empty': [(5, 10)],
    'literal-loop-empty': [(4, 10)],
}
cli = json.loads((root / 'cli.json').read_text())
assert cli['binary']['stale'] is False
assert tuple(run['dialect'] for run in cli['runs']) == profiles
assert len(cli['summary']) == len(expected) * len(profiles)
for name, positions in expected.items():
    for dialect in profiles:
        reads = [item for item in cli['diagnostics'] if item['dialect'] == dialect and Path(item['file']).stem == name]
        assert [(item['line1'], item['col1']) for item in reads] == positions, (name, dialect, reads)
        assert all(not item['suppressed'] and "'x'" in item['message'] for item in reads), reads
    lsp = json.loads((root / f'{name}-lsp.json').read_text())
    assert lsp['binary']['stale'] is False and lsp['result']['publish'] == 'settled', name
    reads = [item for item in lsp['result']['diagnostics'] if item['code'] == 'W210']
    assert [(item['line1'], item['col1']) for item in reads] == positions, (name, reads)
    assert all("'x'" in item['message'] for item in reads), reads
print('20 pinned native runs, 20 fresh CLI and four settled LSP comparisons matched, with zero suppressed W210.')
PY

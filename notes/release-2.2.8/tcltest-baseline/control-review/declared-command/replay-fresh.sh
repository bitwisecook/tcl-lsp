#!/usr/bin/env bash
set -euo pipefail
worktree=$1
target=$2
fixtures=$3
output=$4
cd "$worktree"
mkdir -p "$output"
cp "$fixtures/"{run-native.tcl,stub-write.test,stub-early.test,stub-eager.test} "$output/"
probe=.claude/skills/tcl-probe/tcl_probe.py
for pin in 8.4 8.5 8.6 9.0 9.1; do
    shell="$TCL_LSP_TCL_BIN_DIR/tclsh$pin"
    printf 'puts [info patchlevel]\n' | "$shell" >"$output/$pin.version"
    cmp "$fixtures/$pin.version" "$output/$pin.version"
    for fixture in stub-write stub-early stub-eager; do
        "$shell" "$output/run-native.tcl" "$output/$fixture.test" >"$output/$pin-$fixture.stdout" 2>"$output/$pin-$fixture.stderr"
        cmp "$fixtures/$pin-$fixture.stdout" "$output/$pin-$fixture.stdout"
        cmp "$fixtures/$pin-$fixture.stderr" "$output/$pin-$fixture.stderr"
    done
done
python3 "$probe" diag --json --require-fresh --show-suppressed --code W210 --tcl-bin "$target/debug/tcl" \
    --dialect tcl8.4 --dialect tcl8.5 --dialect tcl8.6 --dialect tcl9.0 --dialect tcl9.1 "$output/"*.test >"$output/cli.json"
for fixture in stub-write stub-early stub-eager; do
    python3 "$probe" lsp diagnostics "$output/$fixture.test" --server-bin "$target/debug/tcl-lsp-server" \
        --language-id tcl8.6 --settle --require-fresh --json >"$output/$fixture-lsp.json"
done
python3 - "$output" <<'PY'
import json
from pathlib import Path
import sys

root = Path(sys.argv[1])
profiles = ('tcl8.4', 'tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1')
expected = {'stub-write': [], 'stub-early': [(7, 10)], 'stub-eager': [(6, 16)]}
cli = json.loads((root / 'cli.json').read_text())
assert cli['binary']['stale'] is False
assert tuple(run['dialect'] for run in cli['runs']) == profiles
assert len(cli['summary']) == len(expected) * len(profiles)
for name, positions in expected.items():
    for dialect in profiles:
        reads = [item for item in cli['diagnostics'] if item['dialect'] == dialect and Path(item['file']).stem == name]
        assert [(item['line1'], item['col1']) for item in reads] == positions, (name, dialect, reads)
        assert all(not item['suppressed'] and "'found'" in item['message'] for item in reads), reads
    lsp = json.loads((root / f'{name}-lsp.json').read_text())
    assert lsp['binary']['stale'] is False and lsp['result']['publish'] == 'settled', name
    reads = [item for item in lsp['result']['diagnostics'] if item['code'] == 'W210']
    assert [(item['line1'], item['col1']) for item in reads] == positions, (name, reads)
    assert all("'found'" in item['message'] for item in reads), reads
print('15 pinned native runs, 15 fresh CLI and three settled LSP comparisons matched, with zero suppressed W210.')
PY

namespace_source="$fixtures/namespace"
namespace_output="$output/namespace"
mkdir "$namespace_output"
cp "$namespace_source/"{run-native.tcl,namespaced-stub.test,namespaced-stub-early.test} "$namespace_output/"
for pin in 8.4 8.5 8.6 9.0 9.1; do
    shell="$TCL_LSP_TCL_BIN_DIR/tclsh$pin"
    printf 'puts [info patchlevel]\n' | "$shell" >"$namespace_output/$pin.version"
    cmp "$namespace_source/$pin.version" "$namespace_output/$pin.version"
    for suffix in '' '-early'; do
        "$shell" "$namespace_output/run-native.tcl" "$namespace_output/namespaced-stub$suffix.test" \
            >"$namespace_output/$pin$suffix.stdout" 2>"$namespace_output/$pin$suffix.stderr"
        cmp "$namespace_source/$pin$suffix.stdout" "$namespace_output/$pin$suffix.stdout"
        cmp "$namespace_source/$pin$suffix.stderr" "$namespace_output/$pin$suffix.stderr"
    done
done
python3 "$probe" diag --json --require-fresh --show-suppressed --code W210 --tcl-bin "$target/debug/tcl" \
    --dialect tcl8.4 --dialect tcl8.5 --dialect tcl8.6 --dialect tcl9.0 --dialect tcl9.1 "$namespace_output/"*.test >"$namespace_output/cli.json"
for fixture in namespaced-stub namespaced-stub-early; do
    python3 "$probe" lsp diagnostics "$namespace_output/$fixture.test" --server-bin "$target/debug/tcl-lsp-server" \
        --language-id tcl8.6 --settle --require-fresh --json >"$namespace_output/$fixture-lsp.json"
done
python3 - "$namespace_output" <<'PY'
import json
from pathlib import Path
import sys

root = Path(sys.argv[1])
profiles = ('tcl8.4', 'tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1')
expected = {'namespaced-stub': [], 'namespaced-stub-early': [(8, 14)]}
cli = json.loads((root / 'cli.json').read_text())
assert cli['binary']['stale'] is False
assert tuple(run['dialect'] for run in cli['runs']) == profiles
assert len(cli['summary']) == len(expected) * len(profiles)
for name, positions in expected.items():
    for dialect in profiles:
        reads = [item for item in cli['diagnostics'] if item['dialect'] == dialect and Path(item['file']).stem == name]
        assert [(item['line1'], item['col1']) for item in reads] == positions, (name, dialect, reads)
        assert all(not item['suppressed'] and "'found'" in item['message'] for item in reads), reads
    lsp = json.loads((root / f'{name}-lsp.json').read_text())
    assert lsp['binary']['stale'] is False and lsp['result']['publish'] == 'settled', name
    reads = [item for item in lsp['result']['diagnostics'] if item['code'] == 'W210']
    assert [(item['line1'], item['col1']) for item in reads] == positions, (name, reads)
    assert all("'found'" in item['message'] for item in reads), reads
print('10 pinned native namespace runs, 10 fresh CLI and two settled LSP comparisons matched, with zero suppressed W210.')
PY

empty_name_source="$fixtures/empty-name"
empty_name_output="$output/empty-name"
mkdir "$empty_name_output"
cp "$empty_name_source/"{run-native.tcl,empty-name-stub.test} "$empty_name_output/"
for pin in 8.4 8.5 8.6 9.0 9.1; do
    shell="$TCL_LSP_TCL_BIN_DIR/tclsh$pin"
    printf 'puts [info patchlevel]\n' | "$shell" >"$empty_name_output/$pin.version"
    cmp "$empty_name_source/$pin.version" "$empty_name_output/$pin.version"
    "$shell" "$empty_name_output/run-native.tcl" "$empty_name_output/empty-name-stub.test" \
        >"$empty_name_output/$pin.stdout" 2>"$empty_name_output/$pin.stderr"
    cmp "$empty_name_source/$pin.stdout" "$empty_name_output/$pin.stdout"
    cmp "$empty_name_source/$pin.stderr" "$empty_name_output/$pin.stderr"
done
python3 "$probe" diag --json --require-fresh --show-suppressed --code W210 --tcl-bin "$target/debug/tcl" \
    --dialect tcl8.4 --dialect tcl8.5 --dialect tcl8.6 --dialect tcl9.0 --dialect tcl9.1 "$empty_name_output/empty-name-stub.test" >"$empty_name_output/cli.json"
python3 "$probe" lsp diagnostics "$empty_name_output/empty-name-stub.test" --server-bin "$target/debug/tcl-lsp-server" \
    --language-id tcl8.6 --settle --require-fresh --json >"$empty_name_output/lsp.json"
python3 - "$empty_name_output" <<'PY'
import json
from pathlib import Path
import sys

root = Path(sys.argv[1])
cli = json.loads((root / 'cli.json').read_text())
lsp = json.loads((root / 'lsp.json').read_text())
assert cli['binary']['stale'] is False and lsp['binary']['stale'] is False
assert len(cli['runs']) == 5 and not cli['diagnostics'], cli
assert lsp['result']['publish'] == 'settled', lsp
assert all(item['code'] != 'W210' for item in lsp['result']['diagnostics']), lsp
print('Five pinned native runs, five fresh CLI and one settled LSP empty-name comparisons matched.')
PY

#!/usr/bin/env bash
set -euo pipefail

inputs=$(cd "$(dirname "$0")" && pwd)
native=$(cd "${2:-$PWD/tmp/native-replay}" && pwd)
receipt="$PWD/tmp/chunk07/merged"

expected_commit=$1
[[ "$(git rev-parse HEAD)" == "$expected_commit" ]]
[[ -z "$(git status --porcelain --untracked-files=normal)" ]]
source scripts/dev/agent-build-env.sh
[[ "$CARGO_TARGET_DIR" == "$PWD/target" ]]
[[ ! -e "$CARGO_TARGET_DIR" ]]
export TCL_LSP_TCL_BIN_DIR="$native/current/bin"
export TCL_LSP_TCL_SOURCE_PARENT="$native/current/src"

mkdir -p tmp/chunk07/c242 "$receipt"
cp "$inputs"/c242/*.tcl tmp/chunk07/c242
for release in 8.4.20 8.5.19 8.6.18 9.0.5 9.1.0; do
    ln -sfn "$native/current/src/tcl$release" "tmp/tcl$release"
done

{
    git rev-parse HEAD
    rustc --version
    cargo --version
    sha256sum tmp/chunk07/c242/*.tcl
} > "$receipt/build-info.txt"
make ensure-bigip-control-rs
python3 rust/bigip-report-gen/assets/prepare_query_wasm.py
cargo build --locked -p tcl-cli -p tcl-lsp-server --bin tcl --bin tcl-lsp-server
"$CARGO_TARGET_DIR/debug/tcl" --version >> "$receipt/build-info.txt"
sha256sum "$CARGO_TARGET_DIR/debug/"{tcl,tcl-lsp-server} >> "$receipt/build-info.txt"
python3 "$inputs/run-c242.py" tmp/chunk07/c242/builtin-dict-ensemble.tcl "$receipt/exact" green | tee "$receipt/exact.txt"
python3 "$inputs/run-merge-controls.py" tmp/chunk07/c242 "$receipt/controls" | tee "$receipt/controls.txt"
python3 "$inputs/run-c6.py" "$inputs/c6" "$receipt/rename" | tee "$receipt/rename.txt"
bash "$native/replay.sh" | tee "$receipt/native.txt"
cp -r "$native/captures" "$receipt/native"
python3 "$inputs/run-merge-native-controls.py" "$native" "$receipt" tmp/chunk07/c242/map-query.tcl "$inputs/c6" | tee "$receipt/native-controls.tsv"
[[ -z "$(git status --porcelain --untracked-files=normal)" ]]
python3 "$inputs/restrictions/run-native.py" "$native" "$inputs/restrictions/explicit-subcommands-native.tcl" | tee "$receipt/explicit-subcommands-native.tsv"
python3 "$inputs/restrictions/run-native.py" "$native" "$inputs/expansion/expanded-map-native.tcl" "$inputs/expansion/expected.stdout" | tee "$receipt/expanded-map-native.tsv"
python3 "$inputs/restrictions/run-native.py" "$native" "$inputs/configure-model/abbreviated-native.tcl" "$inputs/configure-model/abbreviated-expected.stdout" | tee "$receipt/abbreviated-native.tsv"
python3 "$inputs/configure-model/run-parameters-native.py" "$native" "$inputs/configure-model/parameters-native.tcl" "$inputs/configure-model/parameters-expected.stdout" | tee "$receipt/parameters-native.tsv"
python3 "$inputs/restrictions/run-native.py" "$native" "$inputs/redirected/redirected-replace-native.tcl" "$inputs/redirected/expected.stdout" | tee "$receipt/redirected-replace-native.tsv"
python3 "$inputs/restrictions/run-native.py" "$native" "$inputs/opaque-dispatch/opaque-dispatch-native.tcl" "$inputs/opaque-dispatch/expected.stdout" | tee "$receipt/opaque-dispatch-native.tsv"
for name in prefix backing; do
    python3 "$inputs/restrictions/run-native.py" "$native" "$inputs/backing-prefix/dict-$name-native.tcl" "$inputs/backing-prefix/expected.stdout" | tee "$receipt/dict-$name-native.tsv"
done
python3 "$inputs/restrictions/run-native.py" "$native" "$inputs/nested-setters/nested-setters-native.tcl" "$inputs/nested-setters/expected.stdout" | tee "$receipt/nested-setters-native.tsv"

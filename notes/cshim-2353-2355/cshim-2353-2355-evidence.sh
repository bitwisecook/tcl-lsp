#!/usr/bin/env bash
set -euo pipefail

# Run from a clean, revision-matched checkout after other Cargo gates finish.
# Set TCL_PROOF_TARGET to a private target directory; never share it with
# concurrently building worktrees. TCL_PROOF_OUT must be an empty directory.
: "${TCL_PROOF_TARGET:?set a private Cargo target directory}"
: "${TCL_PROOF_OUT:?set an empty receipt directory}"
: "${TCL_PROOF_REV:?set the exact expected git commit}"
test "$(git rev-parse HEAD)" = "$TCL_PROOF_REV"
test -z "$(git status --porcelain)"
test ! -e "$TCL_PROOF_OUT"
mkdir -p "$TCL_PROOF_OUT"
export CARGO_TARGET_DIR="$TCL_PROOF_TARGET"
repo=$(pwd -P)
wrapper=/tmp/tcl-since-225/2189/review/ref-bin-9.0.5/tclsh9.0
oracle=/tmp/tcl-since-225/2333-2354/read-int-pinned.log
test -x "$wrapper"
test -r "$oracle"
printf 'puts [info patchlevel]\n' | "$wrapper" > "$TCL_PROOF_OUT/tcl-version.txt"
test "$(cat "$TCL_PROOF_OUT/tcl-version.txt")" = 9.0.5
cp "$oracle" "$TCL_PROOF_OUT/read-int-9.0.4.txt"
git rev-parse HEAD > "$TCL_PROOF_OUT/revision.txt"
git status --porcelain > "$TCL_PROOF_OUT/status.txt"
rustc --version > "$TCL_PROOF_OUT/rustc.txt"
cargo --version > "$TCL_PROOF_OUT/cargo.txt"
cc --version > "$TCL_PROOF_OUT/cc.txt"
printf '%s\n' "$repo" > "$TCL_PROOF_OUT/checkout.txt"
sha256sum "$wrapper" "$oracle" > "$TCL_PROOF_OUT/oracle-hashes.txt"

# pkga_e2e is disabled on Windows; run on a native non-Windows host with cc.
# The harness compiles pkga.c against the repository's shim header; it does
# not consult tclsh/PATH. Expected vectors are captured against Tcl 9.0.4.
# Capture full build output and structured executable paths from one build.
cargo test -p tcl-cshim --lib --test pkga_e2e --no-run --message-format=json \
    > "$TCL_PROOF_OUT/build.jsonl" 2> "$TCL_PROOF_OUT/build.stderr"
python3 - "$TCL_PROOF_OUT/build.jsonl" "$TCL_PROOF_OUT" <<'PY'
import json, pathlib, sys
rows = [json.loads(line) for line in pathlib.Path(sys.argv[1]).read_text().splitlines()]
found = {}
for row in rows:
    if row.get('reason') != 'compiler-artifact' or not row.get('executable'):
        continue
    target = row['target']
    if row['profile'].get('test') and target['name'] in ('tcl_cshim', 'pkga_e2e'):
        found[target['name']] = row['executable']
if set(found) != {'tcl_cshim', 'pkga_e2e'}:
    raise SystemExit(f'missing test executables (native C cfg required): {found}')
for name, path in found.items():
    pathlib.Path(sys.argv[2], name + '.path').write_text(path + '\n')
PY
pkga=$(cat "$TCL_PROOF_OUT/pkga_e2e.path")
lib=$(cat "$TCL_PROOF_OUT/tcl_cshim.path")
sha256sum "$pkga" "$lib" > "$TCL_PROOF_OUT/test-binary-hashes.txt"
"$pkga" results_and_errors_match_c_tcl_byte_for_byte --exact --nocapture \
    > "$TCL_PROOF_OUT/2353-pkga.log" 2>&1
grep -q '1 passed; 0 failed' "$TCL_PROOF_OUT/2353-pkga.log"
"$lib" ffi::tests::malformed_bytes_ --nocapture > "$TCL_PROOF_OUT/2355-malformed.log" 2>&1
grep -q '2 passed; 0 failed' "$TCL_PROOF_OUT/2355-malformed.log"
"$lib" ffi::tests::modified_utf8_nul_round_trips_through_every_door --exact \
    > "$TCL_PROOF_OUT/2355-nul.log" 2>&1
grep -q '1 passed; 0 failed' "$TCL_PROOF_OUT/2355-nul.log"
"$lib" ffi::tests::utf_ncmp_compares_characters --exact > "$TCL_PROOF_OUT/2355-normal.log" 2>&1
grep -q '1 passed; 0 failed' "$TCL_PROOF_OUT/2355-normal.log"

#!/usr/bin/env bash
set -euo pipefail

receipt_dir=$(cd "$(dirname "$0")" && pwd)
repo_dir=$(cd "$receipt_dir/../.." && pwd)
cd "$repo_dir"
source scripts/dev/agent-build-env.sh

checkpoint=9d2aadad4ee6c518062542ddae3817153cd8e2ca
historical_manifest=a68dcff15d2f495cb13d22a39343764b9beca5fb^
git show "$checkpoint:notes/3040/README.md" > "$receipt_dir/audit-README.md"
git show "$checkpoint:notes/3040/builtin-dict-ensemble.tcl" > "$receipt_dir/builtin-dict-ensemble.tcl"
fixture_sha=a52f8cbe3e9fd136eba1bcbe1120395f1ac6b17fc5fe21c4b7405b1e9fd59aa9
printf '%s  %s\n' "$fixture_sha" "$receipt_dir/builtin-dict-ensemble.tcl" | sha256sum --check

mkdir -p "$receipt_dir"/{current,archive}/{bin,src}
git show "$historical_manifest:rust/tcl-dialect/data/reference-toolchains.tsv" > "$receipt_dir/archive/reference-toolchains-early.tsv"
git ls-remote https://github.com/tcltk/tcl 'refs/tags/core-8-4-20' 'refs/tags/core-8-5-19' \
    'refs/tags/core-8-6-16' 'refs/tags/core-8-6-18' 'refs/tags/core-9-0-4' 'refs/tags/core-9-0-5' \
    'refs/tags/core-9-1-b0' 'refs/tags/core-9-1-0' > "$receipt_dir/upstream-tag-commits.tsv"

TCL_LSP_TCL_BIN_DIR="$receipt_dir/current/bin" \
    TCL_LSP_TCL_SOURCE_PARENT="$receipt_dir/current/src" \
    make ensure-tcl-deps 2>&1 | tee /tmp/ensure-tcl-deps-chunk07-current.log
TCL_LSP_TCL_REFERENCE_MANIFEST="$receipt_dir/archive/reference-toolchains-early.tsv" \
    TCL_LSP_TCL_RELEASES='8.6 9.0 9.1' \
    TCL_LSP_TCL_BIN_DIR="$receipt_dir/archive/bin" \
    TCL_LSP_TCL_SOURCE_PARENT="$receipt_dir/archive/src" \
    make ensure-tcl-deps 2>&1 | tee /tmp/ensure-tcl-deps-chunk07-archive.log

# The installer accepts an exact system Tcl 8.6.16. Build the archive locally
# when it resolved a system interpreter, so the receipt covers the upstream tag.
source scripts/dev/tcl-reference-toolchains.sh
archive86="$receipt_dir/archive/src/tcl8.6.16"
if ! tcl_reference_tclsh_reports_patchlevel "$archive86/unix/tclsh" 8.6.16; then
    {
        TCL_LSP_TCL_REFERENCE_MANIFEST="$receipt_dir/archive/reference-toolchains-early.tsv" \
            TCL_LSP_TCL_SOURCE_PARENT="$receipt_dir/archive/src" \
            bash .claude/skills/fetch-tcl-source/fetch_tcl_source.sh 8.6
        (
            cd "$archive86/unix"
            CFLAGS='-O2 -fcommon -Wno-implicit-int -Wno-implicit-function-declaration' ./configure --disable-shared
            make -j3
        )
    } 2>&1 | tee /tmp/build-tcl-source-chunk07-archive-86.log
fi

#!/usr/bin/env bash
set -euo pipefail

receipt_dir=$(cd "$(dirname "$0")" && pwd)
repo_dir=$(cd "$receipt_dir/../.." && pwd)
source "$repo_dir/scripts/dev/tcl-reference-toolchains.sh"

cd "$receipt_dir"
mkdir -p captures
if (( $# == 0 )); then
    set -- current/8.4 current/8.5 current/8.6 current/9.0 current/9.1 archive/8.6 archive/9.0 archive/9.1
fi

for selection in "$@"; do
    group=${selection%/*}
    release=${selection#*/}
    case $group in
        current) manifest="$repo_dir/rust/tcl-dialect/data/reference-toolchains.tsv" ;;
        archive) manifest="$receipt_dir/archive/reference-toolchains-early.tsv" ;;
        *) printf 'Unrecognised reference group %s\n' "$group" >&2; exit 2 ;;
    esac
    TCL_LSP_TCL_REFERENCE_MANIFEST=$manifest tcl_reference_load_toolchains "$repo_dir"
    expected=$(tcl_reference_patchlevel "$release")
    tag=$(tcl_reference_source_tag "$release")
    executable="$receipt_dir/$group/bin/tclsh$release"
    binary="$receipt_dir/$group/src/tcl$expected/unix/tclsh"
    if [[ ! -x $executable ]]; then
        executable=$binary
    fi
    actual=$(tcl_reference_tclsh_patchlevel "$executable")
    if [[ $actual != "$expected" ]]; then
        printf 'Expected Tcl %s, got %s from %s\n' "$expected" "$actual" "$executable" >&2
        exit 1
    fi
    capture="captures/tcl$actual"
    {
        printf 'patchlevel=%s\nsource_tag=%s\n' "$actual" "$tag"
        awk -v ref="refs/tags/$tag" '$2 == ref { print "source_commit=" $1 }' upstream-tag-commits.tsv
        printf 'cwd=%s\ncommand=' "$PWD"
        printf '%q ' env -u TCL_LIBRARY "$executable" builtin-dict-ensemble.tcl
        printf '\n'
        if [[ $executable != "$binary" ]]; then
            sha256sum "$executable"
        fi
        sha256sum "$binary" builtin-dict-ensemble.tcl
    } > "$capture.meta"
    status=0
    env -u TCL_LIBRARY "$executable" builtin-dict-ensemble.tcl > "$capture.stdout" 2> "$capture.stderr" || status=$?
    printf '%s\n' "$status" > "$capture.status"
    printf '%s\tstatus=%s\tstdout=%s bytes\tstderr=%s bytes\n' \
        "$actual" "$status" "$(wc -c < "$capture.stdout")" "$(wc -c < "$capture.stderr")"
done

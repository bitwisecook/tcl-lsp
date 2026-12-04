#!/usr/bin/env bash
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# SPDX-License-Identifier: AGPL-3.0-or-later

# Hermetic regression for the Wasmtime pin and the SessionStart hook's report.
# A version bump once left the previous release's hashes behind; the checksum
# failure went to stderr, which Claude Code shows to nobody, so sessions
# started without wasmtime unnoticed. Runs the real hook against a fixture
# checkout with a fake curl: nothing is downloaded or installed.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HOOK="$ROOT/.claude/hooks/session-start.sh"
PINS="$ROOT/scripts/dev/wasmtime-release.sh"
INSTALLER="$ROOT/scripts/dev/ensure-test-deps.sh"
failures=0

fail() {
    echo "FAIL: $*" >&2
    failures=$((failures + 1))
}

# --- The pin: every Linux asset of the pinned release has a SHA-256 ---------
(
    # shellcheck source=wasmtime-release.sh
    . "$PINS"
    for arch in x86_64-linux aarch64-linux; do
        asset="$(wasmtime_asset_name "$arch")"
        sha="$(wasmtime_asset_sha256 "$asset")" || { echo "FAIL: no sha256 pinned for $asset" >&2; exit 1; }
        printf '%s\n' "$sha" | grep -Eqx '[0-9a-f]{64}' \
            || { echo "FAIL: malformed sha256 for $asset: $sha" >&2; exit 1; }
    done
    if wasmtime_asset_sha256 "wasmtime-v0.0.0-x86_64-linux.tar.xz" >/dev/null; then
        echo "FAIL: an unpinned asset returned a hash" >&2
        exit 1
    fi
) || fail "wasmtime-release.sh pins"

for script in "$HOOK" "$INSTALLER"; do
    if grep -nE 'WASMTIME_VERSION=|wasmtime-v\$\{WASMTIME_VERSION\}' "$script"; then
        fail "${script#"$ROOT"/} must take the Wasmtime release from wasmtime-release.sh"
    fi
done

# --- The hook's report -------------------------------------------------------
if [ "$(uname -s)" != Linux ] || [ ! -f /etc/ssl/certs/ca-certificates.crt ]; then
    echo "test-session-start: hook report checks need a Debian-style Linux host; skipped"
    [ "$failures" -eq 0 ] || exit 1
    exit 0
fi
command -v jq >/dev/null || { echo "test-session-start: jq is required" >&2; exit 1; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
fixture="$work/repo"
fake_bin="$work/bin"
mkdir -p "$fixture/.claude/hooks" "$fixture/scripts/dev" "$fixture/rust/tcl-dialect/data" "$fake_bin"
cp "$HOOK" "$fixture/.claude/hooks/"
cp "$ROOT/scripts/dev/tcl-reference-toolchains.sh" "$fixture/scripts/dev/"
cp "$ROOT/rust/tcl-dialect/data/reference-toolchains.tsv" "$fixture/rust/tcl-dialect/data/"

# The fixture release never exists under /opt, so the hook always downloads it.
version="0.0.0-session-start-test"
genuine_sha="$(printf 'genuine wasmtime\n' | sha256sum | awk '{print $1}')"
tampered_sha="$(printf 'tampered wasmtime\n' | sha256sum | awk '{print $1}')"
write_pins() {
    {
        printf 'WASMTIME_VERSION=%s\n' "$version"
        sed -n '/^wasmtime_asset_name()/,/^}/p; /^wasmtime_asset_url()/,/^}/p' "$PINS"
        printf 'wasmtime_asset_sha256() {\n'
        if [ "$1" = pinned ]; then
            printf '    case "$1" in wasmtime-v%s-*) echo %s ;; *) return 1 ;; esac\n' "$version" "$genuine_sha"
        else
            printf '    return 1\n'
        fi
        printf '}\n'
    } > "$fixture/scripts/dev/wasmtime-release.sh"
}

{
    printf '%s\n' '#!/bin/sh'
    printf '%s\n' 'while [ $# -gt 0 ]; do'
    printf '%s\n' '    if [ "$1" = -o ]; then out="$2"; shift; fi'
    printf '%s\n' '    shift'
    printf '%s\n' 'done'
    printf '%s\n' 'printf "tampered wasmtime\n" > "$out"'
} > "$fake_bin/curl"
for tool in rsync xz; do
    printf '#!/bin/sh\nexit 0\n' > "$fake_bin/$tool"
done
chmod 0755 "$fake_bin"/*

# Run the hook with the given steps; leaves stdout in $out_json.
run_hook() {
    out_json="$work/stdout.json"
    local status=0
    env CLAUDE_CODE_REMOTE=true CLAUDE_PROJECT_DIR="$fixture" \
        SESSION_START_STEPS="$1" PATH="$fake_bin:$PATH" \
        bash "$fixture/.claude/hooks/session-start.sh" >"$out_json" 2>"$work/stderr" || status=$?
    [ "$status" -eq 0 ] || fail "[$1] hook exited $status; it must exit 0 so the report is read"
    if ! jq -se 'length == 1 and (.[0] | type == "object")' "$out_json" >/dev/null 2>&1; then
        fail "[$1] stdout is not exactly one JSON object:"
        sed 's/^/    /' "$out_json" >&2
        return 1
    fi
    [ "$(jq -r '.hookSpecificOutput.hookEventName' "$out_json")" = SessionStart ] \
        || fail "[$1] hookSpecificOutput.hookEventName is not SessionStart"
}

expect_message() {
    local label="$1" needle="$2"
    jq -r '.systemMessage // empty' "$out_json" | grep -qF -- "$needle" \
        || fail "[$label] systemMessage lacks: $needle"
    jq -r '.hookSpecificOutput.additionalContext' "$out_json" | grep -qF -- "$needle" \
        || fail "[$label] additionalContext lacks: $needle"
}

write_pins pinned
if run_hook install_wasmtime; then
    expect_message mismatch "install_wasmtime: wasmtime v${version} not installed: SHA-256 MISMATCH"
    expect_message mismatch "expected ${genuine_sha}, got ${tampered_sha}"
    expect_message mismatch "Full log: $fixture/tmp/session-start.log"
    grep -qF "ERROR: wasmtime v${version} not installed" "$fixture/tmp/session-start.log" \
        || fail "[mismatch] the log lacks the error"
fi
[ ! -e "/opt/wasmtime-${version}" ] || fail "[mismatch] an unverified download was extracted"

write_pins unpinned
if run_hook install_wasmtime; then
    expect_message unpinned "no sha256 pinned for wasmtime-v${version}-"
fi

if run_hook "setup_tcl_library"; then
    [ "$(jq -r 'has("systemMessage")' "$out_json")" = false ] \
        || fail "[success] a clean run must not warn the user"
    jq -r '.hookSpecificOutput.additionalContext' "$out_json" | grep -qF 'all 1 setup steps succeeded' \
        || fail "[success] additionalContext does not report success"
fi

if run_hook "install_wasmtme"; then
    expect_message unknown-step "install_wasmtme: no such setup step"
fi

mv "$fixture/rust/tcl-dialect/data/reference-toolchains.tsv" "$work/"
if run_hook setup_tcl_library; then
    expect_message abort "stopped early (exit status 1)"
fi

if [ "$failures" -gt 0 ]; then
    echo "test-session-start: $failures failure(s)" >&2
    exit 1
fi
echo "test-session-start: ok"

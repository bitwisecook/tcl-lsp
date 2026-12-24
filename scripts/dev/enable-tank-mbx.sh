#!/usr/bin/env bash
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# SPDX-License-Identifier: AGPL-3.0-or-later

# Route Cargo through mr boxington (mbx) for the rest of a Tank test job.
#
# The compiler cache is an optimisation, never a condition of correctness:
# every problem here ends in a warning and an ordinary Cargo build. Later
# steps read TCL_LSP_TANK_TARGET_SUFFIX, so an uncached build never reuses a
# target directory that mbx has filled.

set -euo pipefail

MBX_VERSION=2.5.1
MBX_SHA256=${TCL_LSP_TANK_MBX_SHA256:-c5251eafab3ca19d00d87649a7948b38365a346b7531930b1b47ed9abf416f4b}
MBX_URL=https://github.com/jdx/mr-boxington/releases/download/v$MBX_VERSION/mbx-x86_64-unknown-linux-gnu.tar.gz

TOOLS=${TCL_LSP_TANK_MBX_TOOLS:-$HOME/.cache/tcl-lsp/tools}
CACHE_ROOT=${TCL_LSP_TANK_MBX_ROOT:-/srv/build-cache/mbx}
SHIMS=${TCL_LSP_TANK_MBX_SHIMS:-${XDG_DATA_HOME:-$HOME/.local/share}/mbx/bin}

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi |
        cut -d' ' -f1
}

# The runner keeps the release archive, so a run needs the network only for a
# new version. The checksum is compared on every run, and each run unpacks a
# copy of its own.
install_mbx() {
    local archive=$TOOLS/mbx-$MBX_VERSION.tar.gz
    if [ ! -f "$archive" ] || [ "$(sha256 "$archive")" != "$MBX_SHA256" ]; then
        mkdir -p "$TOOLS" || return 1
        curl -fsSL --retry 5 --retry-all-errors --connect-timeout 10 --max-time 120 \
            -o "$archive.part" "$MBX_URL" || return 1
        [ "$(sha256 "$archive.part")" = "$MBX_SHA256" ] || return 1
        mv -f "$archive.part" "$archive" || return 1
    fi
    mkdir -p "$BIN" && tar -xzf "$archive" -C "$BIN" mbx
}

plain() {
    echo "$1"
    printf 'MBX_DISABLE=1\nTCL_LSP_TANK_TARGET_SUFFIX=-plain\n' >> "$GITHUB_ENV"
    exit 0
}

[ "${MBX_OFF:-}" != 1 ] || plain 'mbx is switched off (repository variable MBX_DISABLE=1); building with plain Cargo'
[ "${GITHUB_REF_TYPE:-}" != tag ] || plain 'tag build; building with plain Cargo'

BIN=${RUNNER_TEMP:?RUNNER_TEMP must be set}/mbx-$MBX_VERSION
install_mbx || plain "::warning::mbx $MBX_VERSION could not be installed; continuing with plain Cargo"
export PATH="$BIN:$PATH"

# Only a push to the default branch writes the store that later pushes read.
# Everything else, pull requests included, has a store of its own.
store=$CACHE_ROOT/ci-pr
if [ "${GITHUB_EVENT_NAME:-}" = push ] && [ "${GITHUB_REF:-}" = refs/heads/rust ]; then
    store=$CACHE_ROOT/ci-rust
fi
mkdir -p "$store" 2>/dev/null && [ -w "$store" ] ||
    plain "::warning::the mbx store $store is not writable; continuing with plain Cargo"

# An empty remote URL keeps the store on this host: the job has no OIDC token
# for a cache server, and must not get one (release signing trusts it).
export MBX_CACHE_DIR=$store MBX_REMOTE_URL=
if ! timeout 60s mbx setup --yes >/dev/null 2>&1 ||
    ! PATH="$SHIMS:$PATH" timeout 60s "$SHIMS/cargo" --version >/dev/null 2>&1; then
    plain '::warning::mbx is unavailable; continuing with plain Cargo'
fi

# The size is a target that a build can exceed, and both stores share one disk.
# Linked test programs would take most of it, and Tank keeps its target anyway.
printf 'MBX_CACHE_DIR=%s\nMBX_REMOTE_URL=\nMBX_GC_MAX_TOTAL_SIZE=40GiB\nMBX_CACHE_LINKS=0\n' \
    "$store" >> "$GITHUB_ENV"
printf '%s\n' "$BIN" "$SHIMS" >> "$GITHUB_PATH"
echo "mbx enabled with the store $store"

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

CACHE_ROOT=${TCL_LSP_TANK_MBX_ROOT:-/srv/build-cache/mbx}
SHIMS=${TCL_LSP_TANK_MBX_SHIMS:-${XDG_DATA_HOME:-$HOME/.local/share}/mbx/bin}

plain() {
    echo "$1"
    printf 'MBX_DISABLE=1\nTCL_LSP_TANK_TARGET_SUFFIX=-plain\n' >> "$GITHUB_ENV"
    exit 0
}

[ "${MBX_OFF:-}" != 1 ] || plain 'mbx is switched off (repository variable MBX_DISABLE=1); building with plain Cargo'
[ "${GITHUB_REF_TYPE:-}" != tag ] || plain 'tag build; building with plain Cargo'
[ "${MBX_SETUP_OUTCOME:-}" = success ] || plain '::warning::mbx setup failed; continuing with plain Cargo'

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

printf 'MBX_CACHE_DIR=%s\nMBX_REMOTE_URL=\nMBX_GC_MAX_TOTAL_SIZE=60GiB\n' "$store" >> "$GITHUB_ENV"
printf '%s\n' "$SHIMS" >> "$GITHUB_PATH"
echo "mbx enabled with the store $store"

#!/bin/sh
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# SPDX-License-Identifier: AGPL-3.0-or-later

# The Wasmtime CLI release that .claude/hooks/session-start.sh and
# scripts/dev/ensure-test-deps.sh install on Linux, with the SHA-256 of each
# tarball. POSIX sh: ensure-test-deps also runs under macOS's Bash 3.2.
#
# Hashes are keyed by asset name, so bumping WASMTIME_VERSION without pinning
# the new release fails as "no pin" instead of as a checksum mismatch. A stale
# pin once did exactly that and read like a tampered download.

WASMTIME_VERSION="51.0.0"

wasmtime_asset_name() {
    printf 'wasmtime-v%s-%s.tar.xz\n' "$WASMTIME_VERSION" "$1"
}

wasmtime_asset_url() {
    printf 'https://github.com/bytecodealliance/wasmtime/releases/download/v%s/%s\n' \
        "$WASMTIME_VERSION" "$(wasmtime_asset_name "$1")"
}

# Source: the sha256 digests GitHub publishes for each asset of the immutable
# release https://github.com/bytecodealliance/wasmtime/releases/tag/v51.0.0,
# read 2026-12-04. Both equal a fresh download and are subjects of the
# release's Sigstore provenance attestation (Rekor log index 4027118335, signed
# by bytecodealliance/wasmtime publish-artifacts.yml@refs/tags/v51.0.0).
# When bumping, take every hash from the new release's page the same way.
wasmtime_asset_sha256() {
    case "$1" in
        wasmtime-v51.0.0-x86_64-linux.tar.xz)
            echo a18020674fac4107f329bc9ed720ea9c88e4b30a61e8a527787bcce051123d32 ;;
        wasmtime-v51.0.0-aarch64-linux.tar.xz)
            echo a263f34aefad1b24ba4d9ca635ddfea415f4acfe3f3f1bb6d4525c34fc6a7397 ;;
        *) return 1 ;;
    esac
}

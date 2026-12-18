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

WASMTIME_VERSION="51.0.2"

wasmtime_asset_name() {
    printf 'wasmtime-v%s-%s.tar.xz\n' "$WASMTIME_VERSION" "$1"
}

wasmtime_asset_url() {
    printf 'https://github.com/bytecodealliance/wasmtime/releases/download/v%s/%s\n' \
        "$WASMTIME_VERSION" "$(wasmtime_asset_name "$1")"
}

# Source: the sha256 digests GitHub publishes for each asset of the immutable
# release https://github.com/bytecodealliance/wasmtime/releases/tag/v51.0.2,
# read 2026-12-18.
# When bumping, take every hash from the new release's page the same way.
wasmtime_asset_sha256() {
    case "$1" in
        wasmtime-v51.0.2-x86_64-linux.tar.xz)
            echo e612cc8230a5c48671944e35d5f49ebe485c4280ab5caed201ec52b6e5f6ebfe ;;
        wasmtime-v51.0.2-aarch64-linux.tar.xz)
            echo fdf4d72d805860fe370c1f97d4ff92558525f817a58d0f0020add8479bc6f875 ;;
        *) return 1 ;;
    esac
}

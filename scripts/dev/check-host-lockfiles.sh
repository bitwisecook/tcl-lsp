#!/usr/bin/env bash
# tcl-lsp — a Tcl language server and toolchain
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU Affero General Public License for more details.
#
# SPDX-License-Identifier: AGPL-3.0-or-later

# Every tracked Cargo.lock must already match the manifests beside it (#2301).
# `cargo metadata --locked` resolves the dependency graph without compiling and
# refuses to rewrite a stale lockfile. The root workspace's builds already pass
# --locked; this is the only local gate for the standalone roots (the WASM and
# WASI hosts, the runtime, the Zed extension, the Python bindings), which no
# workspace build reaches.
set -euo pipefail

repo_root="${1:-$(git -C "$(dirname -- "$0")" rev-parse --show-toplevel)}"

lockfiles=()
while IFS= read -r -d '' lockfile; do
    lockfiles+=("$lockfile")
done < <(git -C "$repo_root" ls-files -z -- '*Cargo.lock')

if ((${#lockfiles[@]} == 0)); then
    echo "FAIL: no tracked Cargo.lock under $repo_root" >&2
    exit 1
fi

stale=()
for lockfile in "${lockfiles[@]}"; do
    directory="$repo_root/$(dirname -- "$lockfile")"
    if [[ ! -f "$directory/Cargo.toml" ]]; then
        echo "FAIL: $lockfile has no Cargo.toml beside it" >&2
        stale+=("$lockfile")
    elif ! (cd -- "$directory" && cargo metadata --locked --format-version 1 > /dev/null); then
        echo "FAIL: $lockfile does not match its manifests; run \`cargo update --workspace\` in $(dirname -- "$lockfile")" >&2
        stale+=("$lockfile")
    fi
done

if ((${#stale[@]} != 0)); then
    exit 1
fi
echo "ok: ${#lockfiles[@]} tracked Cargo.lock file(s) match their manifests"

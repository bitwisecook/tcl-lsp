#!/usr/bin/env bash
# tcl-lsp — a language server and toolchain for Tcl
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
# You should have received a copy of the GNU Affero General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.
#
# SPDX-License-Identifier: AGPL-3.0-or-later

# Audit every committed Cargo lockfile with the repository supply-chain policy.

set -euo pipefail

repo_root="$(git rev-parse --show-toplevel)"
cd "$repo_root"

lockfiles=()
while IFS= read -r -d '' lockfile; do
    lockfiles+=("$lockfile")
done < <(git ls-files -z -- '*Cargo.lock')

if ((${#lockfiles[@]} == 0)); then
    echo "ERROR: no tracked Cargo.lock files found" >&2
    exit 1
fi

for lockfile in "${lockfiles[@]}"; do
    manifest="${lockfile%Cargo.lock}Cargo.toml"
    if [[ ! -f "$manifest" ]]; then
        echo "ERROR: tracked $lockfile has no adjacent $manifest" >&2
        exit 1
    fi

    echo "==> cargo deny: $manifest ($lockfile)"
    cargo deny --locked --all-features --manifest-path "$manifest" check
done

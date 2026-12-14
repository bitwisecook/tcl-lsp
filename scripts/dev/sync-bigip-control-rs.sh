#!/usr/bin/env bash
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

set -euo pipefail

if (( $# != 0 )); then
    echo "Run make ensure-bigip-control-rs. To update the dependency, edit rust/bigip-control-rs.rev first." >&2
    exit 2
fi

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)

fetch_pinned_dependency() (
    name=$1
    destination="$root/rust/.deps/$name"
    upstream="https://github.com/bitwisecook/$name.git"
    revision=$(<"$root/rust/$name.rev")
    if [[ ! "$revision" =~ ^[0-9a-f]{64}$ ]]; then
        echo "Expected a full SHA-256 commit ID in rust/$name.rev" >&2
        exit 1
    fi

    if [[ -e "$destination" || -L "$destination" ]]; then
        if [[ -L "$destination" || ! -d "$destination/.git" ]] ||
            [[ "$(git -C "$destination" config --local --get remote.origin.url)" != "$upstream" ]]; then
            echo "Move the existing path before fetching $name: $destination" >&2
            exit 1
        fi
        changes=$(git -C "$destination" status --porcelain)
        if [[ -n "$changes" ]]; then
            echo "Preserve your changes in $destination before switching to the pinned revision" >&2
            exit 1
        fi
        if [[ "$(git -C "$destination" rev-parse HEAD)" == "$revision" ]]; then
            return 0
        fi
        if ! git -C "$destination" cat-file -e "$revision^{commit}" 2>/dev/null; then
            git -C "$destination" fetch --quiet origin "$revision"
        fi
        git -C "$destination" -c advice.detachedHead=false checkout --quiet --detach "$revision"
    else
        mkdir -p "$(dirname "$destination")"
        scratch=$(mktemp -d "$root/rust/.deps/$name.XXXXXX")
        trap 'rm -rf "$scratch"' EXIT
        git clone --quiet --no-checkout "$upstream" "$scratch"
        git -C "$scratch" -c advice.detachedHead=false checkout --quiet --detach "$revision"
        mv "$scratch" "$destination"
    fi
)

fetch_pinned_dependency bigip-conf-rs
bash "$root/rust/.deps/bigip-conf-rs/scripts/dev/sync-bigip-conf-tree-rs.sh"
fetch_pinned_dependency bigip-control-rs
fetch_pinned_dependency f5q-rs

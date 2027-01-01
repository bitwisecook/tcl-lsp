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
    echo "Run make ensure-bigip-control-rs. To update the dependency, edit the corresponding rust/*.rev pin first." >&2
    exit 2
fi

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)

fetch_pinned_dependency() (
    name=$1
    destination="$root/rust/.deps/$name"
    upstream="https://github.com/bitwisecook/$name.git"
    pin=$(<"$root/rust/$name.rev")
    object_format=
    if [[ "$pin" =~ ^[0-9a-f]{40}$ ]]; then
        object_format=sha1
    elif [[ "$pin" =~ ^[0-9a-f]{64}$ ]]; then
        object_format=sha256
    fi
    if [[ -n "$object_format" ]]; then
        ref="$pin"
        fetch_ref="$pin"
    elif [[ "$pin" =~ ^[a-zA-Z0-9][a-zA-Z0-9._-]*$ ]]; then
        ref="refs/tags/$pin"
        fetch_ref="$ref:$ref"
    else
        echo "Expected a tag or full commit SHA in the dependency pin file" >&2
        exit 1
    fi
    if [[ -e "$destination" || -L "$destination" ]]; then
        if [[ -L "$destination" || ! -d "$destination/.git" ]] ||
            [[ "$(git -C "$destination" config --local --get remote.origin.url)" != "$upstream" ]]; then
            echo "Move the existing path before fetching $name: $destination" >&2
            exit 1
        fi
        if ! git -C "$destination" rev-parse --verify --quiet "$ref^{commit}" >/dev/null; then
            git -C "$destination" fetch --quiet --depth 1 origin "$fetch_ref"
        fi
        revision=$(git -C "$destination" rev-parse --verify "$ref^{commit}")
        changes=$(git -C "$destination" status --porcelain)
        if [[ -n "$changes" ]]; then
            echo "Preserve your changes in $destination before switching to $pin" >&2
            exit 1
        fi
        if [[ "$(git -C "$destination" rev-parse HEAD)" != "$revision" ]]; then
            git -C "$destination" -c advice.detachedHead=false checkout --quiet --detach "$revision"
        fi
    else
        mkdir -p "$(dirname "$destination")"
        scratch=$(mktemp -d "$root/rust/.deps/$name.XXXXXX")
        trap 'rm -rf "$scratch"' EXIT
        if [[ -n "$object_format" ]]; then
            git -C "$scratch" init --quiet --object-format="$object_format"
            git -C "$scratch" remote add origin "$upstream"
            git -C "$scratch" fetch --quiet --depth 1 origin "$fetch_ref"
        else
            git clone --quiet --depth 1 --branch "$pin" --no-checkout "$upstream" "$scratch"
        fi
        git -C "$scratch" -c advice.detachedHead=false checkout --quiet --detach "$ref^{commit}"
        mv "$scratch" "$destination"
    fi
)

fetch_pinned_dependency bigip-conf-tree-rs
fetch_pinned_dependency bigip-archive-rs
fetch_pinned_dependency bigip-control-rs
fetch_pinned_dependency bigip-conf-rs
fetch_pinned_dependency f5q-rs
fetch_pinned_dependency bigip-irule-testing
fetch_pinned_dependency f5-xc-rs

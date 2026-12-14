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

root=$(git rev-parse --show-toplevel)
destination="$root/rust/vendor/bigip-rs"
revision=${1:-$(cat "$destination/REVISION")}
source_checkout=${2:-}
if [[ ! "$revision" =~ ^[0-9a-f]{64}$ ]]; then
    echo "Expected the full SHA-256 commit ID from bigip-rs" >&2
    exit 1
fi
if [[ -n "$(git -C "$root" status --porcelain -- rust/vendor/bigip-rs)" ]]; then
    echo "Commit the current bigip-rs snapshot changes before replacing it" >&2
    exit 1
fi
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
if [[ -z "$source_checkout" ]]; then
    source_checkout="$scratch/source"
    git clone --quiet --no-checkout https://github.com/bitwisecook/bigip-rs.git "$source_checkout"
fi
mkdir "$scratch/snapshot"
paths=(Cargo.toml README.md LICENSE rust scripts docs bindings)
if git -C "$source_checkout" cat-file -e "$revision:LICENSE-AGPL-3.0" 2>/dev/null; then
    paths+=(LICENSE-AGPL-3.0)
fi
git -C "$source_checkout" archive "$revision" "${paths[@]}" |
    tar -x -C "$scratch/snapshot"
printf '%s\n' "$revision" >"$scratch/snapshot/REVISION"
if [[ -d "$destination" ]]; then
    rm -rf "$destination"
fi
mkdir -p "$(dirname "$destination")"
mv "$scratch/snapshot" "$destination"

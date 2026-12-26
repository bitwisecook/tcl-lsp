#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
revision=$(<"$root/rust/bigip-traffic-map.rev")
destination="$root/rust/tcl-registry/src/traffic_map"
if [[ $# != 1 || ( "$1" != --check && "$1" != --update ) || ! "$revision" =~ ^[0-9a-f]{64}$ ]]; then
    echo "Use --check or --update with an exact bigip-traffic-map revision." >&2
    exit 2
fi

scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
git -C "$scratch" init --quiet --object-format=sha256
git -C "$scratch" fetch --quiet --depth 1 https://github.com/bitwisecook/bigip-traffic-map.git "$revision"
test "$(git -C "$scratch" rev-parse --verify FETCH_HEAD)" = "$revision"

for name in LICENSE profiles.rs events.rs event_categories.rs; do
    source_path="maps/$name"
    if [[ "$name" == LICENSE ]]; then
        source_path="$name"
    fi
    git -C "$scratch" show "$revision:$source_path" > "$scratch/$name"
    if [[ "$1" == --update ]]; then
        cp "$scratch/$name" "$destination/$name"
    else
        cmp "$scratch/$name" "$destination/$name"
    fi
done

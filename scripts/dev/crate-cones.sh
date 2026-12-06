#!/usr/bin/env bash
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# SPDX-License-Identifier: AGPL-3.0-or-later

# Report locked native dependency cones for named packages or the workspace.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/../.."

if (($# == 0)); then
    workspace_packages=$(cargo metadata --locked --no-deps --format-version 1 | python3 -c '
import json
import sys

metadata = json.load(sys.stdin)
members = set(metadata["workspace_members"])
packages = sorted(
    package["name"]
    for package in metadata["packages"]
    if package["id"] in members
)
print(*packages, sep="\n")
')
    roots=()
    while IFS= read -r package; do
        roots+=("$package")
    done <<< "$workspace_packages"
else
    roots=("$@")
fi

count_cone() {
    cargo tree --locked -p "$1" -e "$2" --prefix none --format '{p}' |
        awk '
            NF { lines[$0] = 1 }
            NF && !/^\[/ {
                sub(/ \(\*\)$/, "")
                packages[$0] = 1
            }
            END {
                line_count = 0
                package_count = 0
                for (line in lines) line_count++
                for (package in packages) package_count++
                printf "%d\t%d", line_count, package_count
            }'
}

printf 'Package\tAll edge lines\tAll packages\tNormal/build lines\tNormal/build packages\n'
for root in "${roots[@]}"; do
    all=$(count_cone "$root" normal,build,dev)
    production=$(count_cone "$root" normal,build)
    printf '%s\t%s\t%s\n' "$root" "$all" "$production"
done

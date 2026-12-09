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

# Controls for check-host-lockfiles.sh, with a stand-in `cargo` that records
# where and how it was run: every tracked Cargo.lock is checked with locked
# metadata and nothing else, an untracked one is not, and a stale one fails the
# gate by name without stopping the rest.
set -euo pipefail

gate="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/check-host-lockfiles.sh"
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
root="$scratch/checkout with spaces"
mkdir -p "$root" "$scratch/bin"

cat > "$scratch/bin/cargo" <<'CARGO'
#!/usr/bin/env bash
printf '%s|%s\n' "$PWD" "$*" >> "$CARGO_CALLS"
[[ ! -e STALE ]]
CARGO
chmod +x "$scratch/bin/cargo"
export PATH="$scratch/bin:$PATH" CARGO_CALLS="$scratch/calls"

tracked=(. "rust/a host" editors/zed)
for dir in "${tracked[@]}" untracked; do
    mkdir -p "$root/$dir"
    printf '[package]\nname = "fixture"\n' > "$root/$dir/Cargo.toml"
    printf 'version = 4\n' > "$root/$dir/Cargo.lock"
done
git -C "$root" init -q
for dir in "${tracked[@]}"; do
    git -C "$root" add -- "$dir/Cargo.lock" "$dir/Cargo.toml"
done

fail() { echo "FAIL: $*" >&2; exit 1; }

bash "$gate" "$root" > "$scratch/out" 2>&1 || fail "a current tree fails: $(cat "$scratch/out")"
expected=$(for dir in "${tracked[@]}"; do
    printf '%s|metadata --locked --format-version 1\n' "$(cd "$root/$dir" && pwd)"
done | sort)
[[ $(sort "$scratch/calls") == "$expected" ]] \
    || fail "expected one locked metadata run per tracked lockfile, got: $(cat "$scratch/calls")"

: > "$scratch/calls"
touch "$root/rust/a host/STALE"
if bash "$gate" "$root" > "$scratch/out" 2>&1; then
    fail "a stale lockfile passes"
fi
grep -Fq 'rust/a host/Cargo.lock does not match' "$scratch/out" \
    || fail "the stale lockfile is not named: $(cat "$scratch/out")"
[[ $(wc -l < "$scratch/calls") -eq ${#tracked[@]} ]] \
    || fail "a stale lockfile stopped the remaining checks"

rm "$root/editors/zed/Cargo.toml"
bash "$gate" "$root" > "$scratch/out" 2>&1 && fail "a lockfile without a manifest passes"
grep -Fq 'editors/zed/Cargo.lock has no Cargo.toml' "$scratch/out" \
    || fail "the orphan lockfile is not named: $(cat "$scratch/out")"

echo "ok: check-host-lockfiles controls pass"

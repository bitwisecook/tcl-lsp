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
#
# Show that the committed tree builds to the same bytes twice, or to the bytes
# of a published release asset:
#
#   scripts/release/check_repeat_build.sh PACKAGE BINARY TARGET
#   scripts/release/check_repeat_build.sh PACKAGE BINARY TARGET PUBLISHED_FILE
#
# The first form builds two fresh checkouts, in directories of different
# length and with separate Cargo homes, and compares them. The second builds
# one and compares it with PUBLISHED_FILE; check out the release tag first and
# set TCL_LSP_VERSION to it.
#
# Linux targets build in the pinned container of build_linux_native.sh. macOS
# targets build directly, with the Xcode of the host.
set -euo pipefail

if [[ $# -ne 3 && $# -ne 4 ]]; then
    echo "usage: $0 PACKAGE BINARY TARGET [PUBLISHED_FILE]" >&2
    exit 2
fi
package=$1 binary=$2 target=$3 published=${4:-}
if [[ -n "$published" && ! -f "$published" ]]; then
    echo "error: no such file: $published" >&2
    exit 2
fi

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
commit=$(git -C "$root" rev-parse HEAD)
export GIT_HASH=${commit:0:8}
export TCL_LSP_VERSION=${TCL_LSP_VERSION:-v0.0.0-repeat}
host_cargo=${CARGO_HOME:-$HOME/.cargo}
export RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup}

set -a
# shellcheck source=scripts/release/build-inputs.env
source "$root/scripts/release/build-inputs.env"
set +a

scratch=$(mktemp -d "${REPEAT_BUILD_DIR:-${TMPDIR:-/tmp}}/repeat.XXXXXX")
# The container writes its files as root, so a plain rm may not suffice.
cleanup() {
    rm -rf "$scratch" 2>/dev/null ||
        docker run --rm --volume "$scratch:/scratch" "$RELEASE_IMAGE_UBUNTU" \
            find /scratch -mindepth 1 -delete || true
    rm -rf "$scratch"
}
trap cleanup EXIT

digest() {
    if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi |
        cut -d' ' -f1
}

# build NAME DIRECTORY WORKDIR: leaves the binary at $scratch/NAME.
build() {
    local name=$1 checkout=$2 workdir=$3
    mkdir -p "$checkout" "$checkout.cargo"
    git -C "$checkout" init --quiet
    git -C "$checkout" fetch --quiet --depth 1 "file://$root" "$commit"
    git -C "$checkout" -c advice.detachedHead=false checkout --quiet FETCH_HEAD
    bash "$checkout/scripts/dev/sync-bigip-control-rs.sh"
    cp -R "$host_cargo/bin" "$checkout.cargo/bin"
    (
        cd "$checkout"
        export CARGO_HOME=$checkout.cargo
        unset CARGO_TARGET_DIR
        case "$target" in
            *-linux-gnu)
                RELEASE_WORKDIR=$workdir scripts/release/build_linux_native.sh \
                    "$package" "$binary" "$target"
                ;;
            *-apple-darwin)
                rustup target add "$target"
                cargo build --locked -p "$package" --release --target "$target"
                ;;
            *)
                echo "error: no repeat build for $target" >&2
                exit 2
                ;;
        esac
    ) >&2
    cp "$checkout/target/$target/release/$binary" "$scratch/$name"
    printf '%s  %s\n' "$(digest "$scratch/$name")" "$name build"
}

build first "$scratch/one" /work
if [[ -n "$published" ]]; then
    other=$published
    printf '%s  %s\n' "$(digest "$other")" "$published"
else
    build second "$scratch/a/second/checkout" /somewhere/else/entirely
    other=$scratch/second
fi

if ! cmp "$scratch/first" "$other"; then
    keep=${REPEAT_BUILD_KEEP:-}
    if [[ -n "$keep" ]]; then
        mkdir -p "$keep"
        cp "$scratch/first" "$keep/$binary.first"
        cp "$other" "$keep/$binary.other"
    fi
    echo "FAIL  $binary for $target differs" >&2
    exit 1
fi
echo "PASS  $binary for $target is identical"

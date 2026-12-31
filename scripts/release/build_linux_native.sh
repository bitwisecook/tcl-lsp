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
# Build one released program for one Linux target in its pinned container:
#
#   scripts/release/build_linux_native.sh PACKAGE BINARY TARGET
#
# TCL_LSP_VERSION and GIT_HASH are stamped into the binary and required.
# The binary lands in target/TARGET/release/BINARY. The toolchain comes from
# this host's CARGO_HOME and RUSTUP_HOME, so x86_64 and aarch64 need a host of
# that architecture, and riscv64 any host that runs amd64 images.
#
# RELEASE_WORKDIR moves the checkout inside the container and
# RELEASE_DOCKER_ARGS adds `docker run` options, for check_repeat_build.sh.
set -euo pipefail

if [[ $# -ne 3 ]]; then
    echo "usage: $0 PACKAGE BINARY TARGET" >&2
    exit 2
fi
export PACKAGE=$1 BINARY=$2 TARGET=$3
: "${TCL_LSP_VERSION:?set it to the release tag, e.g. v2.2.8}"
: "${GIT_HASH:?set it to the first 8 digits of the commit}"
export TCL_LSP_VERSION GIT_HASH

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
set -a
# shellcheck source=scripts/release/build-inputs.env
source "$root/scripts/release/build-inputs.env"
set +a

case "$TARGET" in
    x86_64-unknown-linux-gnu | aarch64-unknown-linux-gnu)
        image=$RELEASE_IMAGE_UBI8
        # Red Hat keeps no dated snapshot of the UBI 8 repositories, so the log
        # records which C toolchain this build got.
        prepare='
            microdnf install -y binutils cmake gcc gcc-c++ git make perl pkgconf-pkg-config
            microdnf clean all
            rpm -q binutils cmake gcc glibc-devel
            export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=gcc
            export CC_aarch64_unknown_linux_gnu=gcc
            export AR_aarch64_unknown_linux_gnu=ar'
        verify='scripts/verify-native-versions.sh "$expected" "target/$TARGET/release"'
        ;;
    riscv64gc-unknown-linux-gnu)
        image=$RELEASE_IMAGE_UBUNTU
        # The image has no trust store and the snapshot archive is HTTPS only,
        # so ca-certificates alone comes from the live archive. Both libc
        # development packages are mere recommendations of the GCC packages.
        prepare='
            export DEBIAN_FRONTEND=noninteractive
            apt-get update
            apt-get install -y --no-install-recommends ca-certificates
            apt-get update --snapshot "$RELEASE_UBUNTU_SNAPSHOT"
            apt-get install -y --no-install-recommends --allow-downgrades \
                --snapshot "$RELEASE_UBUNTU_SNAPSHOT" \
                cmake gcc gcc-riscv64-linux-gnu git libc6-dev \
                libc6-dev-riscv64-cross make perl pkg-config qemu-user
            dpkg-query --show binutils cmake gcc gcc-riscv64-linux-gnu libc6-dev-riscv64-cross
            test -f "$(gcc -print-file-name=Scrt1.o)"
            test -f "$(riscv64-linux-gnu-gcc -print-file-name=Scrt1.o)"'
        # The QEMU handshake needs this container's matching sysroot.
        verify='scripts/verify-native-versions.sh "$expected" "target/$TARGET/release" \
                qemu-riscv64 -L /usr/riscv64-linux-gnu
            if [[ "$BINARY" == tcl-lsp-server ]]; then make server-cross-test; fi'
        ;;
    *)
        echo "error: not a released Linux target: $TARGET" >&2
        exit 2
        ;;
esac

workdir=${RELEASE_WORKDIR:-/work}
read -r -a extra <<<"${RELEASE_DOCKER_ARGS:-}"
# Rust comes from the host; only the C toolchain lives in the image.
# shellcheck disable=SC2016
docker run --rm ${extra[@]+"${extra[@]}"} \
    --env TARGET --env PACKAGE --env BINARY --env TCL_LSP_VERSION --env GIT_HASH \
    --env RUSTUP_TOOLCHAIN --env CARGO_PROFILE_RELEASE_TRIM_PATHS \
    --env RELEASE_UBUNTU_SNAPSHOT \
    --env CARGO_HOME=/cargo --env RUSTUP_HOME=/rustup \
    --volume "$root:$workdir" \
    --volume "${CARGO_HOME:-$HOME/.cargo}:/cargo" \
    --volume "${RUSTUP_HOME:-$HOME/.rustup}:/rustup" \
    --workdir "$workdir" \
    "$image" /bin/bash -lc "
            set -euo pipefail
            $prepare"'
            export PATH="/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"
            rustup target add "$TARGET"
            cargo build --locked -p "$PACKAGE" --release --target "$TARGET"
            expected="${TCL_LSP_VERSION#v}+g$GIT_HASH"
            export TCL_LSP_RELEASE_BINARIES="$BINARY"
            '"$verify"

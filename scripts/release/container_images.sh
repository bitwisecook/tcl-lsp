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
# Build the container images from released Linux binaries:
#
#   scripts/release/container_images.sh build VERSION BINDIR
#   scripts/release/container_images.sh push  VERSION BINDIR REGISTRY
#
# BINDIR holds the release assets under their published names
# (tcl-x86_64-unknown-linux-gnu, …) with the release's SHA256SUMS.
#
# `build` makes tcl-lsp-cli:VERSION and tcl-lsp-dev:VERSION for this host's
# architecture in the local image store, and accepts a BINDIR without
# SHA256SUMS, for binaries built here. `push` builds x86_64 and arm64, pushes
# them to REGISTRY, and prints `cli=<digest>` and `dev=<digest>`.
#
# CONTAINER_BUILD_ARGS adds `docker buildx build` options. CONTAINER_BUILDER
# names an existing builder to push with instead of a throwaway one.
set -euo pipefail

BINFMT=docker.io/tonistiigi/binfmt@sha256:400a4873b838d1b89194d982c45e5fb3cda4593fbfd7e08a02e76b03b21166f0
BUILDKIT=docker.io/moby/buildkit:v0.35.2@sha256:806a47f64ca083ba5729962932a9a5221cce2caf09948e20e671161835091f0c
SBOM_SCANNER=docker.io/docker/buildkit-syft-scanner@sha256:a190379321cf51fba8c284a1834555b55e7bf58d577d574db23370461defc430

usage() {
    sed -n 's/^#   scripts/usage: scripts/p' "$0" >&2
    exit 2
}

mode=${1:-}
case "$mode/$#" in
    build/3) registry= ;;
    push/4) registry=$4 ;;
    *) usage ;;
esac
version=${2#v}
bindir=$3
if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z.-]+)?$ ]]; then
    echo "error: not a release version: $2" >&2
    exit 2
fi

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
# shellcheck source=scripts/release/build-inputs.env
source "$root/scripts/release/build-inputs.env"
context=$(mktemp -d)
trap 'rm -rf "$context"' EXIT

triple_for() {
    case "$1" in
        amd64) echo x86_64-unknown-linux-gnu ;;
        arm64) echo aarch64-unknown-linux-gnu ;;
        *) echo "error: no image for architecture $1" >&2; return 1 ;;
    esac
}

# The binary must be listed and match: `sha256sum --ignore-missing` would pass
# an asset that SHA256SUMS does not name.
check_sum() {
    local asset=$1 expected actual
    if [[ ! -f "$bindir/SHA256SUMS" ]]; then
        [[ "$mode" == build ]] && return
        echo "error: $bindir/SHA256SUMS is required to push" >&2
        return 1
    fi
    expected=$(awk -v name="$asset" '$2 == name || $2 == "*" name { print $1 }' "$bindir/SHA256SUMS")
    actual=$(sha256sum "$bindir/$asset" | cut -d' ' -f1)
    if [[ -z "$expected" || "$expected" != "$actual" ]]; then
        echo "error: $asset does not match SHA256SUMS" >&2
        return 1
    fi
}

if [[ "$mode" == push ]]; then
    arches=(amd64 arm64)
else
    arches=("$(docker version --format '{{.Server.Arch}}')")
fi
platforms=
for arch in "${arches[@]}"; do
    triple=$(triple_for "$arch")
    for binary in tcl tcl-mcp tcl-lsp-server; do
        check_sum "$binary-$triple"
        install -D -m 0755 "$bindir/$binary-$triple" "$context/linux/$arch/$binary"
    done
    platforms+=${platforms:+,}linux/$arch
done
cp "$root/LICENSE" "$root/THIRD-PARTY-NOTICES.txt" "$context/"

# One timestamp for every layer, so equal inputs give an equal image.
SOURCE_DATE_EPOCH=$(git -C "$root" log -1 --format=%ct)
export SOURCE_DATE_EPOCH
revision=$(git -C "$root" rev-parse HEAD)

read -r -a extra <<<"${CONTAINER_BUILD_ARGS:-}"
if [[ "$mode" == push ]]; then
    docker run --rm --privileged "$BINFMT" --install arm64 >&2
    builder=${CONTAINER_BUILDER:-}
    if [[ -z "$builder" ]]; then
        builder=tcl-lsp-images-$$
        docker buildx create --name "$builder" --driver docker-container \
            --driver-opt "image=$BUILDKIT" >&2
        trap 'docker buildx rm "$builder" >&2 || true; rm -rf "$context"' EXIT
    fi
    extra+=(--builder "$builder" --provenance=mode=max
        "--attest=type=sbom,generator=$SBOM_SCANNER")
fi

for target in cli dev; do
    name=${registry:+$registry/}tcl-lsp-$target:$version
    if [[ "$mode" == push ]]; then
        output=type=image,name=$name,push=true,rewrite-timestamp=true
    else
        output=type=docker,name=$name,rewrite-timestamp=true
    fi
    if [[ "$target" == cli ]]; then
        description="The tcl command: lint, format, and analyse Tcl and iRules"
    else
        description="Shell, Tcl 8.6 and 9.0, Tcllib, and the tcl-lsp tools"
    fi
    docker buildx build "${extra[@]}" \
        --file "$root/packaging/container/Dockerfile" --target "$target" \
        --build-arg "UBUNTU_SNAPSHOT=$RELEASE_UBUNTU_SNAPSHOT" \
        --platform "$platforms" --output "$output" \
        --metadata-file "$context/$target.json" \
        --label "org.opencontainers.image.title=tcl-lsp-$target" \
        --label "org.opencontainers.image.description=$description" \
        --label "org.opencontainers.image.source=https://github.com/bitwisecook/tcl-lsp" \
        --label "org.opencontainers.image.licenses=AGPL-3.0-or-later" \
        --label "org.opencontainers.image.version=$version" \
        --label "org.opencontainers.image.revision=$revision" \
        "$context" >&2
    if [[ "$mode" == push ]]; then
        digest=$(sed -n 's/.*"containerimage.digest": "\(sha256:[0-9a-f]*\)".*/\1/p' "$context/$target.json")
        [[ -n "$digest" ]] || { echo "error: no digest for $name" >&2; exit 1; }
        echo "$target=$digest"
    fi
done

#!/bin/sh
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# SPDX-License-Identifier: AGPL-3.0-or-later

set -eu

if [ "$#" -ne 1 ] || [ -z "$1" ]; then
    echo "usage: scripts/dev/python-ci-path.sh REPOSITORY_PATH" >&2
    exit 2
fi

case "$1" in
    *.py | *.pyi | typings/* | ruff.toml | pyrightconfig.json | Makefile | \
    .github/workflows/ci.yml | scripts/dev/python-ci-path.sh) exit 0 ;;
    *) exit 1 ;;
esac

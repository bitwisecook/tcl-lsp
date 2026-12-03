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

# Install Corepack from its integrity-locked npm package and enable npm.
set -euo pipefail

bin_dir="${1:?pass the Node.js binary directory}"
elevate="${2:-}"
case "$elevate" in
    ""|sudo) ;;
    *) echo "unsupported privilege helper: $elevate" >&2; exit 1 ;;
esac
repo_root="$(cd "$(dirname "$0")/../.." && pwd)"
package_dir="${repo_root}/scripts/dev/corepack"

npm ci --prefix "$package_dir" --ignore-scripts --no-audit --no-fund
if [ -n "$elevate" ]; then
    sudo ln -sfn "${package_dir}/node_modules/.bin/corepack" "${bin_dir}/corepack"
    sudo env PATH="$PATH" "${bin_dir}/corepack" enable npm --install-directory "$bin_dir"
else
    ln -sfn "${package_dir}/node_modules/.bin/corepack" "${bin_dir}/corepack"
    "${bin_dir}/corepack" enable npm --install-directory "$bin_dir"
fi

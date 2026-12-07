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

# Build the wasm32 query engine and vendor the artifacts into the f5report
# Python package, so `f5report` can embed a live in-browser query console
# without needing the wasm toolchain at report-generation time.
#
# Use the artifact toolchain documented in the report assets README.
set -euo pipefail

case "${1:-}" in
    "") check=false ;;
    --check) check=true ;;
    *) printf 'usage: %s [--check]\n' "$0" >&2; exit 2 ;;
esac
if [ "$#" -gt 1 ]; then
    printf 'usage: %s [--check]\n' "$0" >&2
    exit 2
fi

case "$(rustc --version)" in
    'rustc 1.100.1 '*) ;;
    *) echo "the checked-in query WASM uses Rust 1.100.1" >&2; exit 1 ;;
esac
if [ "$(wasm-bindgen --version)" != "wasm-bindgen 0.2.130" ]; then
    echo "the checked-in query WASM uses wasm-bindgen-cli 0.2.130" >&2
    exit 1
fi
case "$(wasm-opt --version)" in
    'wasm-opt version 134'|'wasm-opt version 134 '*) ;;
    *) echo "the checked-in query WASM uses Binaryen 134.a" >&2; exit 1 ;;
esac

here="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=../../scripts/dev/wasm-cc-env.sh
. "$here/../../scripts/dev/wasm-cc-env.sh"
vendor="$here/../bigip-report-gen/assets"
target="${CARGO_TARGET_DIR:-"$here/target"}"
case "$target" in
    /*) ;;
    *) target="$PWD/$target" ;;
esac
out="$(mktemp -d)"
trap 'rm -rf "$out"' EXIT

wasm_cc_prepare
compiler_version="$(wasm_cc_run "$CC_wasm32_unknown_unknown" --version)"
case "$compiler_version" in
    'clang version 23.1.0-wasi-sdk (https://github.com/llvm/llvm-project 895aa2c896ada719451be2e3673c83da8ddf1141)'*) ;;
    *) echo "the checked-in query WASM uses the clang from WASI SDK 34.0" >&2; exit 1 ;;
esac

# Rust includes the location of panics in release modules. Apply the same
# virtual paths to every crate in this target, including registry dependencies.
root="$(cd "$here/../.." && pwd -P)"
cargo_home="$(cd "${CARGO_HOME:-$HOME/.cargo}" && pwd -P)"
python3 - "$out/cargo-config.toml" "$root" "$cargo_home" "$target" <<'PYCONFIG'
import json
from pathlib import Path
import sys

config, root, cargo_home, target = sys.argv[1:]
remaps = [
    f"--remap-path-prefix={root}=/tcl-lsp",
    f"--remap-path-prefix={cargo_home}/registry/src=/cargo-registry",
    f"--remap-path-prefix={target}=/cargo-target",
]
Path(config).write_text(
    "[target.wasm32-unknown-unknown]\nrustflags = " + json.dumps(remaps) + "\n",
    encoding="utf-8",
)
PYCONFIG

echo "==> cargo build --locked --target wasm32-unknown-unknown --release --no-default-features"
(
    cd "$here"
    # Cargo gives environment flags priority over the target's path remaps.
    # Keep the canonical artifact independent of the host lint configuration.
    env -u RUSTFLAGS -u CARGO_ENCODED_RUSTFLAGS cargo --config "$out/cargo-config.toml" \
        build --locked --target-dir "$target" --target wasm32-unknown-unknown --release --no-default-features
)
wasm="$target/wasm32-unknown-unknown/release/bigip_query_wasm.wasm"

echo "==> wasm-bindgen (no-modules)"
wasm-bindgen "$wasm" --out-dir "$out" --target no-modules --no-typescript

# Make the glue's script_src probe non-fatal.
#
# wasm-bindgen emits, at the very top of `let wasm_bindgen = (function(){…})()`:
#
#     script_src = new URL(document.currentScript.src, location.href).toString();
#
# We inline the glue into the report, so `document.currentScript.src` is "" — and
# `new URL("", base)` THROWS when `base` is a blob: URL, which is exactly what
# `location.href` is when the in-browser generator opens the report as a Blob
# (`blob:https://bitwisecook.github.io/…`). It is fine from https:// and file://,
# which is why this only bites the hosted app.
#
# When that throws, the `let` initialiser never completes and `wasm_bindgen` is
# trapped in the temporal dead zone for the whole page. Every later `typeof
# wasm_bindgen` guard then throws ReferenceError instead of returning "undefined",
# killing print.js, console.js and irule-format.js — no Print button, no Ctrl/Cmd-P,
# no query console.
#
# `script_src` is only used to derive a default `_bg.wasm` path when the caller
# passes no module. The report always passes explicit bytes, so it is dead weight
# here: swallowing the failure costs nothing and leaves `script_src` undefined.
echo "==> patching script_src probe (blob: URLs make new URL() throw)"
python3 - "$out/bigip_query_wasm.js" <<'PY'
import re, sys
p = sys.argv[1]
s = open(p, encoding="utf-8").read()
pat = re.compile(
    r"(\s*)script_src = new URL\(document\.currentScript\.src, location\.href\)\.toString\(\);"
)
if not pat.search(s):
    raise SystemExit("script_src probe not found — did wasm-bindgen change its glue?")
s = pat.sub(
    lambda m: f"{m.group(1)}try {{ script_src = new URL(document.currentScript.src, location.href).toString(); }}"
              f" catch (_) {{ script_src = undefined; }}  // blob: base throws; see build-wasm.sh",
    s, count=1,
)
open(p, "w", encoding="utf-8").write(s)
print("    patched")
PY

echo "==> wasm-opt -Os"
wasm-opt -Os "$out/bigip_query_wasm_bg.wasm" -o "$out/f5query_wasm_bg.wasm"
mv "$out/bigip_query_wasm.js" "$out/f5query_wasm.js"

status=0
for asset in f5query_wasm.js f5query_wasm_bg.wasm; do
    if "$check"; then
        if ! cmp -s "$out/$asset" "$vendor/$asset"; then
            printf 'Stale report asset %s; rerun %s and commit the regenerated file.\n' "$asset" "$0" >&2
            status=1
        fi
    else
        cp "$out/$asset" "$vendor/$asset"
    fi
done
exit "$status"

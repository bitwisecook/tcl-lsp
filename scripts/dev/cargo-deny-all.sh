#!/usr/bin/env bash
# Audit every committed Cargo lockfile with the repository supply-chain policy.

set -euo pipefail

repo_root="$(git rev-parse --show-toplevel)"
cd "$repo_root"

lockfiles=()
while IFS= read -r -d '' lockfile; do
    lockfiles+=("$lockfile")
done < <(git ls-files -z -- '*Cargo.lock')

if ((${#lockfiles[@]} == 0)); then
    echo "ERROR: no tracked Cargo.lock files found" >&2
    exit 1
fi

# Audit each configured target separately. The f5 CLI and MCP server are
# native executables and cannot build for WebAssembly (their Tokio networking
# transport is native-only). Keeping them as WASM roots adds dependencies from
# an unsupported build to the audit, including russh-util's WASM clock. Their
# complete graphs remain audited on every configured native target.
targets=()
while IFS= read -r target; do
    targets+=("$target")
done < <(python3 -c '
import tomllib
with open("deny.toml", "rb") as config:
    for target in tomllib.load(config)["graph"]["targets"]:
        print(target["triple"])
')
if ((${#targets[@]} == 0)); then
    echo "ERROR: no cargo-deny targets configured" >&2
    exit 1
fi

for lockfile in "${lockfiles[@]}"; do
    manifest="${lockfile%Cargo.lock}Cargo.toml"
    if [[ ! -f "$manifest" ]]; then
        echo "ERROR: tracked $lockfile has no adjacent $manifest" >&2
        exit 1
    fi

    if [[ "$manifest" == Cargo.toml ]]; then
        for target in "${targets[@]}"; do
            extra=()
            if [[ "$target" == wasm32-* ]]; then
                extra=(--exclude f5-cli --exclude tcl-mcp)
            fi
            echo "==> cargo deny: $manifest ($lockfile), $target"
            cargo deny --locked --all-features --manifest-path "$manifest" \
                --target "$target" "${extra[@]}" check
        done
    else
        echo "==> cargo deny: $manifest ($lockfile)"
        cargo deny --locked --all-features --manifest-path "$manifest" check
    fi
done

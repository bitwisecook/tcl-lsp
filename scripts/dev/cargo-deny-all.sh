#!/usr/bin/env bash
# Audit every committed Cargo lockfile with the repository supply-chain policy.

set -euo pipefail

repo_root="$(git rev-parse --show-toplevel)"
cd "$repo_root"

lockfiles=()
# Match workspace lockfiles named exactly `Cargo.lock`. The scratchpad mirror
# stores historical lockfile evidence under docs/, not independent workspaces.
while IFS= read -r -d '' lockfile; do
    lockfiles+=("$lockfile")
done < <(git ls-files -z -- ':(glob)**/Cargo.lock' \
    ':(exclude)docs/work/name-handling/scratchpad-mirror/**')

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

status=0
for lockfile in "${lockfiles[@]}"; do
    manifest="${lockfile%Cargo.lock}Cargo.toml"
    if [[ ! -f "$manifest" ]]; then
        echo "ERROR: tracked $lockfile has no adjacent $manifest" >&2
        status=1
        continue
    fi

    if [[ "$manifest" == Cargo.toml ]]; then
        for target in "${targets[@]}"; do
            extra=()
            if [[ "$target" == wasm32-* ]]; then
                extra=(--exclude f5-cli --exclude tcl-mcp)
            fi
            echo "==> cargo deny: $manifest ($lockfile), $target"
            if ! cargo deny --locked --all-features --manifest-path "$manifest" \
                --target "$target" "${extra[@]}" check; then
                status=1
            fi
        done
    else
        echo "==> cargo deny: $manifest ($lockfile)"
        if ! cargo deny --locked --all-features --manifest-path "$manifest" check; then
            status=1
        fi
    fi
done
exit "$status"

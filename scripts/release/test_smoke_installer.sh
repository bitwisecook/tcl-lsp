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

# Offline regression for smoke_installer.sh's affirmative, isolated release
# verification path. The fixture installer refuses to run unless the harness
# selected MCP/skills without exposing the caller's real HOME or Claude CLI.

set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
test_root="$(mktemp -d "${TMPDIR:-/tmp}/tcl-lsp-smoke-installer-test.XXXXXX")"
trap 'rm -rf -- "$test_root"' EXIT

installer="$test_root/install.sh"
sums="$test_root/SHA256SUMS"
f5q_sums="$test_root/f5q-SHA256SUMS"

cat > "$installer" <<'FIXTURE'
#!/bin/sh
set -eu

[ "${TCL_LSP_ASSUME_YES:-}" = 1 ] || {
    echo "fixture: smoke harness did not select affirmative choices" >&2
    exit 31
}
[ "${TCL_LSP_ASSUME_NO:-0}" != 1 ] || {
    echo "fixture: smoke harness still opts out" >&2
    exit 32
}
case "$HOME" in
    "$SMOKE_FIXTURE_PARENT"/tcl-lsp-release-smoke.*/home) ;;
    *) echo "fixture: HOME is not isolated: $HOME" >&2; exit 33 ;;
esac
case "$XDG_CONFIG_HOME:$ZDOTDIR" in
    "$HOME/.config:$HOME") ;;
    *) echo "fixture: config and shell homes are not isolated" >&2; exit 35 ;;
esac
case "$(command -v claude)" in
    "$SMOKE_FIXTURE_PARENT"/tcl-lsp-release-smoke.*/bin/claude) ;;
    *) echo "fixture: real Claude CLI is visible" >&2; exit 34 ;;
esac

prefix="$TCL_LSP_PREFIX"
version="${TCL_LSP_VERSION#v}"
mkdir -p "$prefix"
if [ "${SMOKE_FIXTURE_NO_SKILLS:-0}" != 1 ]; then
    mkdir -p "$HOME/.claude/skills/tcl-fixture-one" \
        "$HOME/.claude/skills/tcl-fixture-two"
fi

for name in tcl f5; do
    case "$name" in
        f5) reported="f5-query ${TCL_LSP_F5Q_VERSION#v}" ;;
        *)  reported="$name $version" ;;
    esac
    cat > "$prefix/$name" <<CLI
#!/bin/sh
case "\${1:-}" in
    --version) echo "$reported" ;;
    --help) echo "usage: $name" ;;
    *) exit 2 ;;
esac
CLI
    chmod +x "$prefix/$name"
done

cat > "$prefix/tcl-mcp" <<MCP
#!/bin/sh
read -r request
printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"serverInfo":{"name":"fixture","version":"$version+fixture"}}}'
MCP
chmod +x "$prefix/tcl-mcp"

: > "$SMOKE_FIXTURE_SUMS"
: > "$SMOKE_FIXTURE_F5Q_SUMS"
for name in tcl f5 tcl-mcp; do
    if command -v sha256sum >/dev/null 2>&1; then
        digest="$(sha256sum "$prefix/$name" | awk '{print $1}')"
    else
        digest="$(shasum -a 256 "$prefix/$name" | awk '{print $1}')"
    fi
    case "$name" in
        f5) manifest="$SMOKE_FIXTURE_F5Q_SUMS" ;;
        *)  manifest="$SMOKE_FIXTURE_SUMS" ;;
    esac
    printf '%s  %s-fixture\n' "$digest" "$name" >> "$manifest"
done
FIXTURE
chmod +x "$installer"

output="$({
    TMPDIR="$test_root" \
    SMOKE_FIXTURE_PARENT="$test_root" \
    SMOKE_FIXTURE_SUMS="$sums" \
    SMOKE_FIXTURE_F5Q_SUMS="$f5q_sums" \
    TCL_LSP_INSTALLER_URL="file://$installer" \
    TCL_LSP_SUMS_URL="file://$sums" \
    TCL_LSP_F5Q_VERSION=v2.2.8 \
    TCL_LSP_F5Q_SUMS_URL="file://$f5q_sums" \
    MIN_SKILLS=2 \
        bash "$repo_root/scripts/release/smoke_installer.sh" v9.9.9
} 2>&1)"

case "$output" in
    *"[ok]   MCP server answers initialize and reports 9.9.9"*) ;;
    *) printf '%s\n' "$output" >&2; echo "missing MCP protocol/version success" >&2; exit 1 ;;
esac
case "$output" in
    *"[ok]   f5 sha256 present in bitwisecook/f5-cli v2.2.8 SHA256SUMS"*"[ok]   f5 --version reports 2.2.8"*) ;;
    *) printf '%s\n' "$output" >&2; echo "missing f5-query release verification" >&2; exit 1 ;;
esac
case "$output" in
    *"[ok]   2 skills under"*) ;;
    *) printf '%s\n' "$output" >&2; echo "missing isolated skills success" >&2; exit 1 ;;
esac
case "$output" in
    *"Installer smoke test passed for v9.9.9."*) ;;
    *) printf '%s\n' "$output" >&2; echo "fixture smoke did not pass" >&2; exit 1 ;;
esac

if find "$test_root" -mindepth 1 -maxdepth 1 -name 'tcl-lsp-release-smoke.*' | grep -q .; then
    echo "smoke harness left its isolated root behind" >&2
    exit 1
fi

set +e
missing_output="$({
    TMPDIR="$test_root" \
    SMOKE_FIXTURE_PARENT="$test_root" \
    SMOKE_FIXTURE_SUMS="$sums" \
    SMOKE_FIXTURE_F5Q_SUMS="$f5q_sums" \
    SMOKE_FIXTURE_NO_SKILLS=1 \
    TCL_LSP_INSTALLER_URL="file://$installer" \
    TCL_LSP_SUMS_URL="file://$sums" \
    TCL_LSP_F5Q_VERSION=v2.2.8 \
    TCL_LSP_F5Q_SUMS_URL="file://$f5q_sums" \
    MIN_SKILLS=2 \
        bash "$repo_root/scripts/release/smoke_installer.sh" v9.9.9
} 2>&1)"
missing_status=$?
set -e

if [ "$missing_status" -eq 0 ]; then
    printf '%s\n' "$missing_output" >&2
    echo "smoke harness passed despite missing requested skills" >&2
    exit 1
fi
case "$missing_output" in
    *"[fail] "*"/.claude/skills does not exist (expected >= 2 skills)"*) ;;
    *) printf '%s\n' "$missing_output" >&2; echo "missing absent-skills failure" >&2; exit 1 ;;
esac

echo "ok - release installer smoke selects MCP/skills in an isolated environment"

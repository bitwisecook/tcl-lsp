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
# Run the locally built images the way a CI user would:
#
#   scripts/release/test_container_images.sh VERSION
set -euo pipefail

version=${1:?usage: test_container_images.sh VERSION}
version=${version#v}
cli=tcl-lsp-cli:$version
dev=tcl-lsp-dev:$version

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
project=$(mktemp -d)
trap 'rm -rf "$project"' EXIT
chmod 0755 "$project"
printf 'proc greet {name} {\n    puts "hello $nmae"\n}\n' >"$project/bad.tcl"
printf 'proc greet {name} {\n    puts "hello $name"\n}\n' >"$project/good.tcl"
printf 'when HTTP_REQUEST {\n    HTTP::respond 200 content [HTTP::uri]\n}\n' >"$project/bad.irule"
chmod 0644 "$project"/*

fail() {
    printf 'FAIL  %s\n' "$1" >&2
    [[ $# -lt 2 ]] || printf '%s\n' "$2" >&2
    exit 1
}
pass() { printf 'PASS  %s\n' "$1"; }

# expect LABEL STATUS PATTERN COMMAND...
expect() {
    local label=$1 want=$2 pattern=$3 output status=0
    shift 3
    output=$("$@" 2>&1) || status=$?
    [[ $status -eq $want ]] || fail "$label: exit status $status, expected $want" "$output"
    grep -Eq -- "$pattern" <<<"$output" || fail "$label: no match for $pattern" "$output"
    pass "$label"
}

# No network, no writable root, no capabilities: nothing a linter needs.
locked=(docker run --rm --network=none --read-only --cap-drop=ALL
    --security-opt=no-new-privileges --volume "$project:/work:ro")

for image in "$cli" "$dev"; do
    user=$(docker image inspect --format '{{.Config.User}}' "$image")
    case "$user" in
        '' | 0 | 0:* | root | root:*) fail "$image runs as root" ;;
    esac
    pass "$image runs as $user"
    container=$(docker create "$image")
    for text in LICENSE THIRD-PARTY-NOTICES.txt; do
        docker cp -q "$container:/usr/share/doc/tcl-lsp/$text" "$project/copied" || true
        cmp -s "$root/$text" "$project/copied" || fail "$image has no $text, or an old one"
        rm -f "$project/copied"
    done
    docker rm "$container" >/dev/null
    pass "$image has the licence and the third-party notices"
done

expect 'cli reports its version' 0 "^tcl .*" "${locked[@]}" "$cli" --version
expect 'cli passes clean Tcl' 0 '' "${locked[@]}" "$cli" lint good.tcl
expect 'cli reports a misspelt variable' 1 W210 "${locked[@]}" "$cli" lint bad.tcl
expect 'cli reports a tainted iRule' 1 'IRULE|T1' "${locked[@]}" "$cli" lint bad.irule
expect 'cli works for any user id' 1 W210 "${locked[@]}" --user 12345:12345 "$cli" lint bad.tcl
if "${locked[@]}" --entrypoint /bin/sh "$cli" -c true >/dev/null 2>&1; then
    fail 'cli contains a shell'
fi
pass 'cli contains no shell'

in_dev() { docker run --rm -i --network=none --cap-drop=ALL "$dev" "$@"; }
expect 'dev has Tcl 8.6 and Tcllib' 0 '^8\.6\.[0-9]+ ' in_dev bash -c \
    'echo "puts \"[info patchlevel] [package require json]\"" | tclsh8.6'
expect 'dev has Tcl 9.0' 0 '^9\.0\.' in_dev bash -c 'echo "puts [info patchlevel]" | tclsh9.0'
expect 'dev has git, make, and curl' 0 '' in_dev bash -c 'git --version && make --version && curl --version'
expect 'dev has tcl' 0 '^tcl ' in_dev tcl --version
expect 'dev has tcl-mcp' 0 '"serverInfo"' in_dev tcl-mcp <<<'{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"image-check","version":"0"}}}'
request='{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null,"rootUri":null,"capabilities":{}}}'
expect 'dev has tcl-lsp-server' 0 '"capabilities"' in_dev bash -c \
    'printf "Content-Length: %d\r\n\r\n%s" "${#1}" "$1" | timeout 60 tcl-lsp-server || true' _ "$request"

echo "container images: ok"

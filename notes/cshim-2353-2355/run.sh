#!/usr/bin/env bash
set -euo pipefail
repo=${TCL_PROOF_REPO:-/workspace/tcl-lsp}
base=/tmp/tcl-since-225/new-intake/2763/oracle-9.0.5
out=/tmp/cshim-oracle
for version in 9.0.4 9.0.5; do
    if [[ $version == 9.0.4 ]]; then
        headers="$repo/tmp/tcl9.0.4/generic"
        library="$repo/tmp/tcl9.0.4/unix/libtcl9.0.a"
        tcl_library="$repo/tmp/tcl9.0.4/library"
    else
        headers="$base/tmp/tcl9.0.5/generic"
        library="$base/build/libtcl9.0.a"
        tcl_library="$base/tmp/tcl9.0.5/library"
    fi
    cc -std=c99 -Wall -Wextra -Werror -I"$headers" "$out/probe.c" "$library" \
        -ldl -lz -lpthread -lm -o "$out/probe-$version" 2> "$out/$version-build.stderr"
    TCL_LIBRARY="$tcl_library" "$out/probe-$version" > "$out/$version.stdout" 2> "$out/$version.stderr"
    sha256sum "$headers/tcl.h" "$library" "$out/probe-$version" "$out/$version.stdout" \
        "$out/$version.stderr" "$out/$version-build.stderr" > "$out/$version.sha256"
done
cmp "$out/9.0.4.stdout" "$out/9.0.5.stdout"

#!/usr/bin/env bash
set -euo pipefail
root=/tmp/tcl-since-225/2330
results=$(mktemp -d "$root/source-all-releases.XXXXXX")
refs=/tmp/tcl-since-225/2189/review/ref-bin-9.0.5
binaries=$(realpath "${1:?Specify target directory}")/debug
unset TCL_LIBRARY
export LC_ALL=C.UTF-8
for release in 8.4 8.5 8.6 9.0 9.1; do
    for fixture in outer-latin1-as-iso outer-utf8-as-iso outer-default; do
        script="$root/$fixture.tcl"
        status=0
        "$refs/tclsh$release" "$script" > "$results/$release-$fixture.c.stdout" 2> "$results/$release-$fixture.c.stderr" || status=$?
        printf '%s\n' "$status" > "$results/$release-$fixture.c.status"
        for adapter in vm standalone; do
            case "$adapter" in
                vm) command=("$binaries/tclvm");;
                standalone) command=("$binaries/examples/run_script" --quiet);;
            esac
            status=0
            prefix="$results/$release-$fixture.$adapter"
            "${command[@]}" --tcl-version "$release" "$script" > "$prefix.stdout" 2> "$prefix.stderr" || status=$?
            printf '%s\n' "$status" > "$prefix.status"
            cmp "$results/$release-$fixture.c.status" "$prefix.status"
            cmp "$results/$release-$fixture.c.stdout" "$prefix.stdout"
            if [[ "$release" == 8.4 && "$fixture" != outer-default ]]; then
                grep -Fx 'wrong # args: should be "source fileName"' "$results/$release-$fixture.c.stderr" >/dev/null
                grep -Fx -e 'wrong # args: should be "source fileName"' -e 'error: wrong # args: should be "source fileName"' "$prefix.stderr" >/dev/null
            else
                cmp "$results/$release-$fixture.c.stderr" "$prefix.stderr"
            fi
            printf '%s %s %s status %s\n' "$release" "$fixture" "$adapter" "$status"
        done
    done
done
printf 'Receipts %s\n' "$results"

#!/usr/bin/env bash
# run-products.sh OUT SCRIPT TAG RUN_SCRIPT TCLVM — standalone and tclvm per release, each in a fresh directory.
set -u
mkdir -p "$1"; out=$(realpath "$1"); script=$(realpath "$2"); tag=$3; sa=$(realpath "$4"); vm=$(realpath "$5")
for r in 8.4 8.5 8.6 9.0 9.1; do
  for kind in sa vm; do
    d=$(mktemp -d)
    if [ $kind = sa ]; then cmd=("$sa" --quiet --tcl-version "$r" "$script"); else cmd=("$vm" --tcl-version "$r" "$script"); fi
    (cd "$d" && env -u TCL_LIBRARY LC_ALL=C.UTF-8 "${cmd[@]}" >"$out/$kind-$tag-$r.stdout" 2>"$out/$kind-$tag-$r.stderr" </dev/null; echo $? >"$out/$kind-$tag-$r.status")
    rm -rf "$d"
    if cmp -s "$out/c-$r.stdout" "$out/$kind-$tag-$r.stdout"; then echo "$r $kind-$tag: same"; else echo "$r $kind-$tag: DIFF ($(diff "$out/c-$r.stdout" "$out/$kind-$tag-$r.stdout" | grep -c '^>') lines)"; fi
  done
done

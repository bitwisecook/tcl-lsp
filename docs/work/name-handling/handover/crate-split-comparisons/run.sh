#!/usr/bin/env bash
# usage: run.sh <dis|diag|opt> <tcl-binary> <outdir>
# Set TCL_LSP_REPO to run against another checkout (for example an older worktree).
# Runs from the repository root so corpus paths resolve; output is normalised to repo-relative paths.
set -euo pipefail
mode=$1; bin=$(realpath "$2"); out=$(realpath -m "$3")
here=$(cd "$(dirname "$0")" && pwd)
repo=${TCL_LSP_REPO:-$(git -C "$here" rev-parse --show-toplevel)}
mkdir -p "$out"
unset TCL_LIBRARY
export RUST_MIN_STACK=${RUST_MIN_STACK:-67108864}
cd "$repo"
norm() { sed -e "s#$repo/##g"; }
i=0
case $mode in
  dis)
    while read -r f; do i=$((i+1))
      for v in 8.4 8.6 9.0 9.1; do timeout 120 "$bin" dis --dialect "tcl$v" "$repo/$f" 2>&1 | norm > "$out/$i.dis.$v" || true; done
    done < "$here/dis-corpus.txt" ;;
  diag)
    while read -r f; do i=$((i+1))
      timeout 300 "$bin" diag "$repo/$f" 2>&1 | norm > "$out/$i.diag" || true
      case $f in tmp/tcllib-2.0/*|tmp/tcl9*/library/*|tmp/tcl8*/library/*)
        for v in 8.4 9.0; do timeout 300 "$bin" diag --dialect "tcl$v" "$repo/$f" 2>&1 | norm > "$out/$i.diag.$v" || true; done ;;
      esac
    done < "$here/diag-corpus.txt" ;;
  opt)
    while read -r f; do i=$((i+1))
      for v in 8.4 8.6 9.0 9.1; do
        timeout 120 "$bin" opt --dialect "tcl$v" "$repo/$f" 2>&1 | norm > "$out/$i.opt.$v" || true
      done
    done < "$here/dis-corpus.txt" ;;
  *) echo "mode must be dis, diag or opt" >&2; exit 2 ;;
esac

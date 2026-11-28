#!/bin/bash
# commit.sh MSGFILE -- PATHS... [-- SHARED_FILE=CONTENT_FILE ...]
# Commits PATHS (working tree state, deletions included) plus shared files with given contents,
# through a temporary index, leaving others' staged work alone.
set -e
cd /home/user/tcl-lsp
msg=$1; shift; [ "$1" = "--" ] && shift
paths=(); shared=()
while [ $# -gt 0 ] && [ "$1" != "--" ]; do paths+=("$1"); shift; done
[ "$1" = "--" ] && shift
shared=("$@")
export GIT_INDEX_FILE=$(mktemp -u /tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/idx.XXXX)
git read-tree HEAD
git add -A -- "${paths[@]}"
for kv in "${shared[@]}"; do f=${kv%%=*}; c=${kv#*=}; b=$(git hash-object -w "$c"); git update-index --cacheinfo 100644,$b,$f; done
git commit -q -F "$msg"
rm -f $GIT_INDEX_FILE; unset GIT_INDEX_FILE
allp=("${paths[@]}"); for kv in "${shared[@]}"; do allp+=("${kv%%=*}"); done
git reset -q HEAD -- "${allp[@]}" 2>/dev/null || true
git log --oneline -1 | cat

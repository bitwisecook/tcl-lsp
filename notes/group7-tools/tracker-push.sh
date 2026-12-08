#!/usr/bin/env bash
# usage: tracker-push.sh "commit message"
set -u
cd /home/user/tracker
python3 render-todo.py
git add -A
git diff --cached --quiet || git commit -q -m "$1"
for i in 1 2 3 4 5; do
  if git push origin tracker-g7:codex/audit-checkpoint-166b8926 2>&1 | grep -q -- '->'; then echo pushed; git log --oneline -1; exit 0; fi
  git fetch -q origin codex/audit-checkpoint-166b8926
  if ! git merge --no-edit FETCH_HEAD >/dev/null 2>&1; then
    git checkout --theirs TODO.md 2>/dev/null
    if git diff --name-only --diff-filter=U | grep -qv TODO.md; then echo "non-TODO conflict"; git status --short; exit 1; fi
  fi
  python3 render-todo.py
  git add -A
  git diff --cached --quiet || git commit -q -m "Merge tracker; re-render TODO.md"
  sleep $((i*2))
done
echo "push failed"; exit 1

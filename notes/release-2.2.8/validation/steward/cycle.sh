#!/bin/bash
# usage: cycle.sh <last board sha> <last rust sha>
R=/home/user/tcl-lsp; W=/tmp/claude-0/s/297483460055/scratchpad/whiteboard; cd $R
for b in rust coord/whiteboard codex/audit-checkpoint-166b8926; do git fetch -q origin "+refs/heads/$b:refs/remotes/origin/$b"; done
date -u +%FT%H:%MZ; echo "rust $(git rev-parse --short origin/rust) board $(git rev-parse --short origin/coord/whiteboard) audit $(git rev-parse --short origin/codex/audit-checkpoint-166b8926)"
echo "## board commits"; git log --format='%h %cI %s' $1..origin/coord/whiteboard
echo "## board diff"; git diff -U0 $1 origin/coord/whiteboard -- WHITEBOARD.md | grep '^+[^+]' | cut -c1-900
echo "## merges"; git log --first-parent --format='%h %s' $2..origin/rust
echo "## rust checks"; gh api "repos/bitwisecook/tcl-lsp/commits/$(git rev-parse origin/rust)/check-runs?per_page=100" --jq '[.check_runs[]|(.conclusion // .status)]|group_by(.)|map("\(.[0])=\(length)")|join(" ")'
echo "## PRs"; gh api 'repos/bitwisecook/tcl-lsp/pulls?state=open&per_page=100' --jq '.[]|[.number,.head.sha,.head.ref,.updated_at]|@tsv' | while read n s r u; do echo "$n ${s:0:9} $r $u :: $(gh api "repos/bitwisecook/tcl-lsp/commits/$s/check-runs?per_page=100" --jq '([.check_runs[]|(.conclusion // .status)]|group_by(.)|map("\(.[0])=\(length)")|join(" ")) + " FAIL:" + ([.check_runs[]|select(.conclusion=="failure")|.name]|join(","))') open_threads=$(gh api repos/bitwisecook/tcl-lsp/pulls/$n/ccr/review_threads --jq '[.[]|select(.resolved|not)]|length')"; done
echo "## branches"; git ls-remote origin 'refs/heads/codex/2.2.8-*' 'refs/heads/claude/*' | sort > /tmp/claude-0/s/297483460055/scratchpad/br.new; [ -f /tmp/claude-0/s/297483460055/scratchpad/br.old ] && diff /tmp/claude-0/s/297483460055/scratchpad/br.old /tmp/claude-0/s/297483460055/scratchpad/br.new; mv /tmp/claude-0/s/297483460055/scratchpad/br.new /tmp/claude-0/s/297483460055/scratchpad/br.old
echo "## new issues"; gh api 'repos/bitwisecook/tcl-lsp/issues?state=all&sort=created&per_page=12' --jq '.[]|select(.pull_request==null and .number>3448)|[.number,.state,.created_at,.title]|@tsv'
echo "## sections"; for n in 01 02 03 04 08 11 13 14 18; do echo "$n $(git show origin/coord/whiteboard:WHITEBOARD.md | awk -v n=$n '$0~"^### "n" "{f=1;next}/^### /{f=0} f&&/^- (Owner|State|Last check-in|Synced)/{printf "%s | ",substr($0,1,170)}')"; done

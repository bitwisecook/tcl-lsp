S=/tmp/claude-0/s/409314351984/scratchpad; cd /home/user/whiteboard; git pull -q --rebase origin coord/whiteboard
echo "== board, last 70 min"; git log --since='70 minutes ago' --format='%h %s' | grep -v 'wb 08'
echo "== lines new since last check"; git diff $(cat $S/lastboard 2>/dev/null || git rev-parse 'HEAD@{70 minutes ago}') HEAD -- WHITEBOARD.md PROMPTS.md | grep '^+' | grep -iE '@08|@all|hold|lift|clearance|released|A00\.|steward' | cut -c1-500
gh api 'repos/bitwisecook/tcl-lsp/releases?per_page=1' --jq '.[0].tag_name'
cd /home/user/tcl-lsp; git fetch -q origin rust; echo "rust $(git rev-parse --short=9 origin/rust)"
for b in claude/2.2.8-08-3006 claude/2.2.8-08-3017 claude/eloquent-pasteur-rq0n2c; do m=$(git merge-base origin/$b origin/rust); echo "$b $(git merge-tree --write-tree origin/$b origin/rust >/dev/null 2>&1 && echo clean || echo CONFLICT) shared: $(comm -12 <(git diff --name-only $m origin/$b|sort) <(git diff --name-only $m origin/rust|sort)|tr '\n' ' ')"; done
for p in 3234 3243 3245; do gh api repos/bitwisecook/tcl-lsp/pulls/$p --jq '[.number,.state,.head.sha[:9],.comments,.review_comments]|@tsv'; done
cd /home/user/whiteboard; python3 $S/wb.py "Last check-in=@NOW"; git commit -qam "wb 08: check-in, PRs held

Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_017u5g3M3KZ7B3iuzxJzrXno"; git push -q origin coord/whiteboard 2>&1 | grep -v remote; git rev-parse HEAD > $S/lastboard; git status -sb | head -n 1

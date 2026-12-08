# #2384 — W240 on a rotated `for` whose body runs once

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs).

Branch `claude/group10-2384`, commit 8f446c1b, stacked on the #2382 PR head 6d8ed479 (PR #2801): the rotated
loop's header fact `HeaderFact::Once` keeps a body that runs exactly once from W240. Waiting for #2801 to merge,
then rebase onto rust, red-first, suites, gates and its own PR.

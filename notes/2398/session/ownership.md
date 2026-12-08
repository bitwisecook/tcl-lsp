# Session baseline

GitHub was checked on 8 December 2026. The live issue inventory matched all 453 indexed issues, with no newer issue than #2763. The set of open issues in scope matched `current-open.tsv`. #2559 remains excluded. #2733 is open and partly fixed. #2728 is closed as completed. #2425 is open, and its handoff PR #2773 is open at `32292e3d5`.

```sh
gh api --paginate 'repos/bitwisecook/tcl-lsp/issues?state=all&sort=created&direction=desc&per_page=100' --jq '.[]|select(.pull_request==null)|[.number,.state,.title,.html_url,([.assignees[].login]|join(",")),([.labels[].name]|join(",")),.state_reason]|@tsv'
gh pr view 2773 -R bitwisecook/tcl-lsp --json state,headRefOid,assignees,reviewDecision,url
gh issue view 2398 -R bitwisecook/tcl-lsp --comments
```

[#2398](https://github.com/bitwisecook/tcl-lsp/issues/2398) is open, unassigned, and labelled `bug` and `compiler`. GitHub search and the fetched branch history showed no open product PR for it. The audit tracker already records the historical five-release reproduction. The writable product checkout starts from `c4a93f80bf91ed98f36fa235b3e21014858e99d1` on `codex/audit-correctness-20261208`.

The archived implementation patch is based on `4df95ee01adcd2c78ed958e38920a3589f406b01`. It guards the immediate target but leaves transitive evaluations unproven. The rebased regression patch in `../current-review/test-first-current.patch` applies to the current product base. The fresh product and reference interpreters are building.

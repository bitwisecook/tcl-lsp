# Start-up prompts

Give a new agent the common part followed by one lane.

## Common

> You are taking one lane of the `work` catch-up in bitwisecook/tcl-lsp. Read `WHITEBOARD.md` and your lane in `ISSUES.md` on `origin/coord/work-whiteboard`, then `AGENTS.md` on `origin/work`. Claim your lane in the board and push it. Start a branch from `origin/work` and open PRs into `work`; never push to `rust` or another agent's branch. For each issue, bring its regression test from `rust` first, see it fail, fix the shared owner in `work`'s crates, and check against the pinned tclsh releases. Port behaviour; do not cherry-pick `rust` commits. Update the issue's row and the log as you go. Keep `coord/whiteboard` untouched.

## Lanes

- **A.** Take the rows marked fails, then sort the 84 failing `value_transfers_cli_opt`, `value_transfers_cli_witnesses`, `miscompile_cli_opt`, `rebound_builtin_variables_cli_opt`, `script_reads_cli_opt` and `target_source_reads_cli` tests into wrong output and missing rewrites. Fix wrong output first.
- **B.** Start with the #3144 and #3145 family: tcltest constraints, guards and test order in W210. `rust`'s tests are in `value_transfers_cli_diag`.
- **C.** Port #2776 by behaviour (plan items 667 to 673). Add `diag --format` first, because 33 or more tests cannot run without it.
- **D.** Start with #2672 (a crash), #3027 and #3073 (`interp cancel`), then #3074. Then run the tclsh parity vectors on both runtimes.
- **E.** Nothing has been measured in the editor yet. Bring `rust`'s LSP end-to-end tests across first and record the failures.
- **F.** Many rows have no example to run. Read each issue, find the `rust` test that closed it, and run that.
- **G, H.** Held by the catch-up thread.
- **I.** Starts when every other lane is covered.

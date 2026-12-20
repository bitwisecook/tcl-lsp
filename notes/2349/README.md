Owner: group 2 agent.

## 2026-12-08 fix (worktree /home/user/wt-2349, branch claude/regexp-store-error-2349, stacked on #2342's branch)

- probe.tcl; c-<rel>.txt pinned tclsh; vm-before.txt / runtime-before.txt (fresh binaries) differ;
  vm-after.txt: all five releases match.
- Release fact `TclVersion::regex_store_error_names_variable` (8.4, 8.5: C stores with flags 0 and
  writes `couldn't set variable "NAME"`, no errorCode; 8.6+ keep the store's error with
  TCL_LEAVE_ERR_MSG) + `CmdError::regex_variable_store` (tcl-cmd-core).
- VM cmd_regexp.rs `regex_store_error` for regexp and regsub stores; 8.6+ codes come from #2342.
- Runtime cmd_regex.rs `store_error`: regexp now routes through `var_error` (was "couldn't set match
  variable" on every release), 8.4/8.5 wrap for both; a confined store keeps its refusal
  (engine_cases.rs confinement test no longer special-cases regexp).
- Regressions: tcl-vm parity vector regex_store_errors (runtime.skip: runtime sets no 8.6+ codes),
  runtime/rust/tests/regex_store_release.rs (messages, all five releases). red.log / runtime-red.log
  fail before, green.log / runtime-green.log pass after.

## 2026-12-16 chunk 10 replay

The archived local commit could not be found in the repository. The shared regression `e4dd987f5` reproduced the standalone's generic match-store error and the VM's missing legacy wrapper. The control checks whole matches, capture variables, indexed matches, scalar-as-array lookup, failed write traces, `regsub`, and successful and nonmatching calls.

Both complete Tcl shell parity harnesses passed against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 at `3357a5433`. Tcl 8.4 and 8.5 return `couldn't set variable "m"` with `NONE` on a failed scalar write to array `m`. Tcl 8.6 through 9.1 return `can't set "m": variable is array` with `TCL WRITE VARNAME`. The modern scalar-element failure uses `TCL LOOKUP VARNAME s`. The standalone now uses the same variable-store diagnostic as its ordinary variable-writing commands, including the confinement result.

The fixture and pinned file and stdin records are `rust/tcl-vm/tests/data/tclsh_parity/regexp_store_errors.{tcl,expect}` on `codex/2.2.8-10-2349`. Local release gates and merged replay are pending.

Fresh products on `a0cc8659b` matched all 20 stdout, stderr and status comparisons against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0, covering the archived report and the complete store-error fixture. The fresh Tcl 9.0 CLI probe exited 0 with a W211 hint on the scalar control and one suppressed optimiser entry. [Archived control](chunk-10/archived-2349-comparison.json) [Expanded control](chunk-10/pinned-2349-comparison.json) [Probe](chunk-10/fresh-2349-probe.log)

`make rust-check` passed on `de2fbd76b`, including all 393 WASM command-backing checks. `make prep-pr` is running on the same head.

Both local gates passed on `de2fbd76b` with all 30 smoke tests. Full TclVM and standalone suites are in progress.

At `de2fbd76b`, 1,778 TclVM tests and 1,035 standalone tests passed, including both TclVM WASM coroutine executions and the pinned shell harnesses. Both local gates and all 435 dialect and command-core tests passed on that head. `f92b74991` merged `5fef6418a` under Q05.5. The intervening changes are outside the regexp store-error owner paths. [PR #3062](https://github.com/bitwisecook/tcl-lsp/pull/3062) is open and subscribed. [TclVM test results](owner-vm-de2fbd76b.txt) [Standalone test results](owner-standalone-de2fbd76b.txt)

All eight [required checks](https://github.com/bitwisecook/tcl-lsp/actions/runs/49866694202) and exact-head review passed on `f92b74991`. The branch merged the disjoint upstream commit `e48bf4fc3` under Q05.5 and now publishes `509bc0f63`. [Synced CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49873909929) [Exact-head review request](https://github.com/bitwisecook/tcl-lsp/pull/3062#issuecomment-7781599281)

All eight [required checks](https://github.com/bitwisecook/tcl-lsp/actions/runs/49873909929) and exact code review passed on `509bc0f63`. Merged the disjoint `8fd3a9191` under Q05.5 and pushed `b3293c12e` to PR #3062. [Synced CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49886759491) [Review request](https://github.com/bitwisecook/tcl-lsp/pull/3062#issuecomment-7783306148)

[Review of the cancellation-synced head](https://github.com/bitwisecook/tcl-lsp/pull/3062#discussion_r4952406207) found that TclVM's Tcl 8.4 and 8.5 wrapper replaced the embedded-host confinement result. The fail-first test at `c5c20ab2a` reproduces the refusal for regexp output. The final candidate `7211ce524` preserves the store's completion for confined scalars and array elements, including the original spelling and error options. Ordinary Tcl variable errors still use the legacy wrapper. All 23 embedding tests, nine regexp integration tests and both five-release shell parity checks pass. [Red result](chunk-10/confinement-red-c5c20ab2a.txt) [Green results](chunk-10/confinement-green-7211ce524.txt)

On 20 December, merged current `rust` `fdeecbe76` into the confinement review branch at `2d50d3f08`. Exact `make rust-check` passed, including agreement for all 393 command backings. The smoke gate is running before promotion into PR #3062. [Rust gate](chunk-10/rust-check-2d50d3f08.txt)

Both local gates passed on `2d50d3f08`, with all 30 smoke tests. The same head is published on PR #3062. The confinement review thread is resolved and exact-head CI and review were requested. [Smoke gate](chunk-10/prep-pr-2d50d3f08.txt) [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50616385554) [Review follow-up](https://github.com/bitwisecook/tcl-lsp/pull/3062#issuecomment-7885426556)

The published `2d50d3f08` passed all 23 embedding tests, including both regexp commands with scalar and array host confinement on the five Tcl profiles. The fresh CLI exits 0 with the archived W211 hint and one suppressed optimiser entry. [Embedding tests](chunk-10/review-embed-2d50d3f08.txt) [Fresh CLI](chunk-10/review-cli-2d50d3f08.log) [CLI hash](chunk-10/review-cli-2d50d3f08.sha256)

## Ready for ordered merge

PR #3062 at `2d50d3f08` passed all eight required CI contexts. Code review completed clean on that exact head, its review thread is resolved, and `fdeecbe76` is contained in the PR. Both exact local gates passed with all 30 smoke tests. The PR is ready to merge once whiteboard Q10.6 permits the runtime sequence. Clean merged replay remains pending. [CI ledger](chunk-10/ci-2d50d3f08.tsv) [Exact code review receipt](chunk-10/review-state-2d50d3f08.txt) [CI run](https://github.com/bitwisecook/tcl-lsp/actions/runs/50616385554)

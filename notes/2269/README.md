# Exact alias registration tokens

Fresh TclVM at `e0ab8f2b7` rejected `interp alias {} ::vendor::unpack` as an arity error. Its qualified creation and dispatch already worked. Standalone resolved descriptions through the current command table, so a relative spelling described a qualified alias and the original token stopped working after rename.

The archived TclVM regression turned red at `06bd2dd88`. The shared file and stdin control was generated with Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0, including the 8.4 reuse rule at `da6d4b403`. The registration belongs to the source interpreter and survives rename, hide and expose. Reusing the token after a rename retires the first alias on 8.4. Tcl 8.5–9.1 preserve both aliases and prepend `::` to the new token. For example, reusing `::aliasProbe::such` yields `::::aliasProbe::such` on those releases.

The shared index at `06abb6fd8` associates each token with a command generation. The TclVM archive regression passed, including nested safe interpreters, hiding, exposure, replacement and deletion of an alias target. The complete standalone shell-parity harness passed, including the all-release alias-registration vector. The combined #2269 and #2275 candidate at `a60508672` passed both complete shell-parity harnesses and the four TclVM cross-interpreter tests. The standalone creation surface covers its immediate-child to parent alias model. The same change handles description, listing and deletion of tokens in descendants via the existing path resolver.

The synced candidate `7f22884f7` merges the background-error fix and passed `make rust-check` with agreement across all 393 core command backings. The smoke build will restart after the dict checks. Its incomplete Cargo target was cleared when free space reached 1.5 GiB during the cancellation owner suites. [Rust gate](chunk-10-rust-check-7f22884f7.txt)

## Handoff verification

On `a90ab30d1`, 2,004 workspace tests passed, including both WASM coroutine runs. The standalone suite passed 1,038 tests and failed `cmd_alias::tests::aliases_lists_every_alias`. The test expects `= store` from the old sorted table. The runtime and all five pinned C Tcl shells return `store =`. The standalone shell parity harness passed. The suite failure stopped the final fresh product matrix before it began. No PR has been opened. [Workspace suite](handoff/owner-workspace-a90ab30d1.txt) [Standalone suite](handoff/owner-standalone-a90ab30d1.txt) [Native control](handoff/alias-order.tcl)

## 2026-12-20 restart

Merged `rust` `fdeecbe76` and corrected the standalone alias-order test at `db6235927`. The targeted unit test passes with the order shown by all five C Tcl references. Both release gates are running on the synced branch. [Focused result](handoff/alias-order-db6235927.txt)

The separately rebuilt Tcl 9.0.4 reference named by #2275 also prints `store =` for the standalone ordering assertion. [Tcl 9.0.4 output](handoff/alias-order-9.0.4.log)

Exact prep-pr passed all 30 smoke tests on `db6235927`. The owner suites and fresh TclVM and standalone product replay are running. The current matrix includes the original #2275 fixture and the additional Tcl 9.0.4 reference. [Smoke receipt](handoff/prep-pr-db6235927.txt)

The exact `db6235927` owner suites passed all 2,004 workspace tests and 1,040 standalone tests, including the two Wasmtime coroutine paths and the corrected alias-order assertion. Fresh independent runtime products are building for the last release matrix. [Owner test receipt](handoff/owner-suites-db6235927.txt)

## Current product verification

Fresh TclVM and standalone builds at `db6235927` match all 96 stdout, stderr and status comparisons against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.0.5 and 9.1.0. The matrix includes all five archived alias cases, both shared token fixtures and the original #2275 report. The fresh CLI returns zero diagnostics for the #2269 description control and #2275 report. Both local gates and both complete owner suites passed on this head. [Pinned matrix](handoff/db6235927-pinned.json) [Binary hashes](handoff/db6235927-products.sha256) [Description probe](handoff/db6235927-cli-diagnostics.log) [Child alias probe](handoff/db6235927-2275-cli-diagnostics.log)

[PR #3214](https://github.com/bitwisecook/tcl-lsp/pull/3214) publishes the verified `db6235927` head into `rust`. The branch contains `fdeecbe76`. [Exact CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50621709280) and [exact review](https://github.com/bitwisecook/tcl-lsp/pull/3214#issuecomment-7886221104) are pending.

# Chunk 10 package candidate

Work branch `codex/2.2.8-10-2189` starts at `32922c361`. The current verified candidate is `953556fd8`. Both complete runtime shell parity harnesses passed against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0, with file and stdin controls. Twelve TclVM package diagnostics and fourteen environment tests passed.

## C82

The fresh TclVM regression at `cb23b613e` reports `stable` in a newly created child with an opted-in host. The standalone chooses stable providers in all four child states. Tcl 8.5 through 9.1 select `1.0 2.0a1 2.0a1 1.0` for fresh cold, opted-in, safe opted-in and cold-again children. The host refresh test confirms that replacing the environment of an existing interpreter preserves its latched preference.

Both engines now read preference during fresh bootstrap from the host snapshot used to seed `env`. The shared fixture is `rust/tcl-vm/tests/data/tclsh_parity/child_package_preference.tcl`. The Tcl 8.4 fixture skips the preference control because that package release lacks the feature.

## C83

Early in the chunk both products listed equivalent registrations twice and returned empty scripts for equivalent spellings they had not registered verbatim. The shared index introduced at `1164869cf` uses the pinned Tcl parser's equality key. Enumeration preserves original spelling and order. The newest registration replaces the script and its file origin.

On repin, winning registrations are re-indexed in order for the new release. An invalid suffix-bearing registration stays stored but cannot satisfy an earlier Tcl pin. A valid registration on the earlier release can be selected there. When registrations become equivalent after returning to Tcl 9, the first registered spelling and last script win. Neither adapter restores a registration already replaced by an equivalent one. Both products have a repin regression covering that sequence, and the shared equality-key tests passed.

## C87 and C88 controls

The original modern TclVM control skipped the callback's newly registered loader. Standalone missed direct provides when no loader existed and reported a false missing-package error for a failing direct-provide conflict. The release-specific discovery rule keeps Tcl 8.4 and 8.5's direct-provide priority and uses loader priority on Tcl 8.6 through 9.1. The selected-loader validation reports the conflict and removes the wrong provided version while keeping the loader. Callback errors retain priority, and bad callback completion codes produce the release's BADRESULT diagnostic. The retry fixture invokes an unproviding loader twice and verifies its error and absence of a provided version on both attempts.

The umbrella issue remains open. PR gates and post-merge replay are still pending.

## Fresh comparison on the current upstream base

On `b00aab04e` with `rust` at `df34b7b46`, all 439 platform, dialect and shared-command tests pass. Both freshly built runtime runners match all 60 stdout, stderr and status comparisons against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.

The six controls cover child preference, package-loader identity, unknown callback completion, and the archived C88 callback-and-loader and exact selected/unselected cases. The CLI freshness probe exited 0 with a W214 unused parameter hint in the synthetic handler and three suppressed optimiser entries. [Raw comparisons](pinned-2189-comparison.json) [Fresh CLI probe](fresh-2189-probe.log) [Product hashes](pinned-2189-products.sha256)

The synced package candidate `7b3aba51c` passed `make rust-check` after merging the interpreter-tree background-error change. Both implementations retain the startup snapshot in the child creation path. The incomplete smoke target was cleared to make room for the cancellation owner suites. [Rust gate](rust-check-7b3aba51c.txt)

The package branch merged the cancellation changes from `c9321c731` at `3ea934d7e`. All 439 platform, dialect and shared-command tests passed on that head, including the pinned package version oracle. The overlapped runtime gates and fresh product comparison are pending. [Shared owner results](owner-shared-3ea934d7e.txt)

On resumed `ac7476494` with `rust` `fdeecbe76`, all 439 platform, dialect and shared-command tests passed. The separately rebuilt Tcl 9.0.4 reference named by #2189 reproduced the stock `package.test` results. It passed 395 out of 403 tests, skipped eight and failed zero. [Shared tests](owner-shared-ac7476494.txt) [Tcl 9.0.4 output](native-package-test-9.0.4.log)

The exact Rust gate passed on `ac7476494` with all 393 core backings in agreement. Prep-pr is running, followed by owner suites and fresh product comparison on this head. [Gate receipt](rust-check-ac7476494.txt)

Both exact local gates passed on `ac7476494` with all 30 smoke tests. The full touched-crate suites and the fresh package replay with the three C88 controls are running before the PR. [Prep-pr receipt](prep-pr-ac7476494.txt)

## Core package bootstrap loaders

The exact workspace suite at `ac7476494` failed TclOO’s package-version test at `package versions tcl::oo`. Pinned C Tcl shows that TclOO is provided and carries the built-in loader script where the release includes it. Merely provided packages such as Tcl report no loader versions. Standalone already follows that core descriptor. The new shared shell rows and TclVM unit assertion at `70f5f7a83` reproduce the missing TclVM stub. [Workspace failure](core-loader-review/tcloo-owner-red-ac7476494.txt) [Focused fail-first](core-loader-review/package-core-bootstrap-red.log) [Native control](core-loader-review/core-loader-pinned.log)

At `5339f1b2a`, both runtimes read the stub script from the core package descriptor, and the shared index distinguishes bootstrap from explicit registrations. TclVM re-pins explicit loaders and reseeds the built-in stub. The seven TclVM package tests, the previously failing TclOO test and fourteen standalone package tests all pass. Fresh products are building. [TclVM package tests](core-loader-review/package-core-green-5339f1b2a.log) [TclOO test](core-loader-review/package-tcloo-green-5339f1b2a.log) [Standalone tests](core-loader-review/package-runtime-green-5339f1b2a.log) [Saved bootstrap commits](core-loader-review/bootstrap-wip.mbox)

Fresh products built at `5339f1b2a` match all 72 comparisons on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.0.5 and 9.1.0. This includes the child interpreter package bootstrap, release-pinned loader identity, unknown and ifneeded ordering, and three archived C88 retry controls. The `tcl_probe.py --require-fresh` diagnostic probe exits zero with no diagnostics. The refreshed local release gates and full touched-crate tests follow. [Pinned transcripts](core-loader-review/replay-pinned.json) [Fresh CLI](core-loader-review/replay-cli-diagnostics.log) [Product hashes](core-loader-review/replay-products.sha256)

The corrected `5339f1b2a` passes exact `make rust-check`, including agreement across 393 command backings. Its exact `prep-pr` and complete owner suites are running. [Rust gate](rust-check-5339f1b2a.txt)

Exact `prep-pr` also passed on `5339f1b2a`, with all 30 smoke tests. Full touched-workspace and standalone suites are active on the same SHA. [Prep-pr](prep-pr-5339f1b2a.txt)

The complete candidate owner suites at `5339f1b2a` pass 2224 workspace and 1041 standalone tests. This includes both WASM coroutine executions, TclOO package version variables and the pinned startup and package discovery controls. The two release gates, fresh paired product replay and owner suites are complete. [Workspace suites](owner-workspace-5339f1b2a.txt) [Standalone suite](owner-standalone-5339f1b2a.txt)

All eight required CI checks and clean exact review passed on PR #3219 at `d6bbd9205cc8d5ee87664c2a8acf3c32a5caae0b`. All review threads are resolved. The release merge order still places this after #3040, #2349 and the alias repair. Recheck the base before merging and replay the package controls from a clean build of the resulting merge. [Required checks](core-loader-review/ci-d6bbd9205.tsv) [Exact GitHub review](core-loader-review/pr-3219-github-d6bbd9205.json)

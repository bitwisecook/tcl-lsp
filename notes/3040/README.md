# TclVM built-in ensemble configuration

The [reduced fixture](builtin-dict-ensemble.tcl) creates and reconfigures a user ensemble, reads the built-in `dict` map, adds a subcommand, calls it and restores the map. Run `tclvm --tcl-version 9.0 builtin-dict-ensemble.tcl` from this directory with freshly built products from `rust` `f95c03d89`. Compare against `tclsh9.0 builtin-dict-ensemble.tcl`.

TclVM on the 8.5, 8.6, 9.0 and 9.1 profiles prints `user {supplied sample}` and `builtin 0`. It exits 1 at line 9 with `"::dict" is not an ensemble command`. All seven Tcl 8.5–9.1 pins print `user {supplied sample}`, `builtin 1`, `added {supplied sample} size 1` and `restored 1`, with exit 0 and empty stderr. Tcl 8.4 and the matching TclVM profile reject the unavailable `namespace ensemble` subcommand with exit 1 and empty stdout. [Runtime issue #3040](https://github.com/bitwisecook/tcl-lsp/issues/3040)

`ns_ensemble_configure` already reads and alters `Command::Ensemble` bindings. The runtime needs the built-in `dict` map and dispatch to agree with that operation. The standalone-runtime replay is pending. The failure also reproduced in #1655's supplied-script control on all six supported TclOO releases. [Clay factory evidence](../1655/README.md)

The same fixture provides a separate diagnostic control for #2992. Fresh CLI and settled LSP agree on W001 at CLI 11:24 and LSP 10:23 on the valid mapped subcommand. The later call at CLI 13:34 and LSP 12:33 follows restoration and Tcl catches its expected unknown-subcommand error. Run `tcl_probe.py diag FILE --require-fresh --show-suppressed --dialect tcl9.0` and `tcl_probe.py lsp diagnostics FILE --require-fresh --settle --language-id tcl9.0`, selecting the fresh binaries. Repeat for Tcl 8.5, 8.6 and 9.1. [Existing diagnostic issue](https://github.com/bitwisecook/tcl-lsp/issues/2992#issuecomment-7755659084)

## 2026-12-16 chunk 10 candidate

Fresh TclVM and standalone builds at `e0ab8f2b7` both reported `builtin 0` and rejected the map on 8.5–9.1. The shared file and stdin regression `e1bd99170` failed in both Rust runtimes for that reason. The steward confirmed the ordinary namespace ensemble with release-filtered registry mappings.

Both complete Tcl shell parity harnesses passed on `7c76ee778` against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The expanded fixture verifies the registry's exact map keys, qualified and abbreviated arity messages, an already executed procedure after changing `-map`, restoration, and restricting the map to explicit `-subcommands`. The existing loop frame controls passed as well. Backing generation, local gates, and merged replay are pending.

## Intrinsic attestation and fresh release gates

The first full TclVM suite exposed missing stock dict intrinsic attestation. The guard regression failed first, then passed with the existing ensemble binding owner checking the live stock configuration and live canonical backing commands. It exercises guarded dispatch after changing the map and restoring it. Both complete runtime parity harnesses passed with this fix.

Both local gates passed on `1e8fb22ed` with `rust` at `df34b7b46`. Prep-pr passed all 30 smoke tests. Command backing reported agreement on all 393 core registry commands. The [fresh expanded runtime control](chunk-10/pinned-3040-comparison.json) matches all ten executions by stdout, stderr and status across Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.

The [exact archived control](chunk-10/archived-3040-comparison.json) matches both products on 8.5–9.1. On 8.4, all three binaries return status 1 and empty stdout with the same supported namespace options. The wording and runner error trace differ. The [fresh diagnostic probe](chunk-10/fresh-3040-probe.log) still flags the added subcommand at CLI 11:24. Chunk 07 owns this C242/W001 report under #2992 and confirmed the same ensemble model. [Product hashes](chunk-10/pinned-3040-products.sha256)

## Ensemble rewrite arity

The full TclVM suite on `1e8fb22ed` failed two collection controls: compiled dict set and unset used the internal implementation command in their arity messages. The Tcl 8.6.18, 9.0.5 and 9.1.0 disassemblies use `invokeReplace` for these invalid calls and preserve the original usage name. Tcl 8.5 also labels the variable `varName`, while later releases use `dictVarName`. Direct calls to the qualified implementation preserve their qualified names on every supporting release.

The expanded control at `f1b2993f3` pins the five compiled dict mutations and direct qualified calls, including the release-specific error codes. Fresh products reproduced all four TclVM divergences and the standalone's Tcl 8.5 wording divergence. `1af5c7886` passes the original source prefix to the compiled runtime invocation and shares the variable usage spelling between the two adapters. Candidate verification is underway. [Fresh red comparisons](chunk-10/dict-mutator-arity-red.json) [Full suite failures](chunk-10/dict-mutator-full-suite-red.txt)

Fresh products built from `1af5c7886` agree with C Tcl on all ten comparisons of the expanded ensemble and mutation-arity control. The TclVM collections suite passes all 69 tests, including the two original failures. The full suites and release gates are pending on the updated candidate. [Fresh comparisons](chunk-10/dict-mutator-arity-green.json)

At `1af5c7886`, the full `tcl-cmd-core` and TclVM suites passed 2,001 tests and doctests across 73 targets with zero ignored, including both WASM coroutine executions and the full pinned shell harness. The standalone owner suite is running. [Test results](owner-vm-1af5c7886.txt)

The full standalone suite found two library-test failures on `1af5c7886`. The new dict ensemble reported correct backing but lacked intrinsic guard attestation, and the backing test still expected `::tcl::dict::get` to be absent. The fail-first rename and retargeting control is pushed at `db313c942` on `5fef6418a`.

At `dfd7b40f4` the standalone guard validates the live shipped map and the identity of each builtin target. The new guard, 787 standalone library tests, and the complete five-pin standalone shell parity harness pass. The backing assertion now checks the registered `::tcl::dict::get` handler. [Fail-first run](chunk-10/dict-attestation-red-db313c942.log) [Test results](chunk-10/standalone-guard-tests.txt)

The synced dict candidate `dfd7b40f4` passed its exact `make rust-check` with zero backing disagreements among 393 core commands. Prep-pr is at the smoke compilation phase. [Rust gate](chunk-10-rust-check-dfd7b40f4.txt)

All 30 prep-pr smoke tests passed on `dfd7b40f4`. The refreshed shared-command, TclVM, registry, xtask and standalone owner suites are running on the same head before the final pinned products and fresh CLI probe. [Smoke result](chunk-10-prep-pr-dfd7b40f4.txt)

The full owner suites on `dfd7b40f4` passed 3,775 workspace tests across 98 targets and 1,038 standalone tests across 30 targets. They include the 283 xtask tests, both WASM coroutine executions, the pinned Tcl shell harnesses and the canonical dict target guard. [Owner suite results](chunk-10-owner-suites-dfd7b40f4.txt)

[PR #3069](https://github.com/bitwisecook/tcl-lsp/pull/3069) publishes `1553d8824` after merging `rust` `8fd3a9191` under Q05.5. The fresh products on `dfd7b40f4` match 18 of 20 pinned comparisons. The two Tcl 8.4 namespace ensemble refusals match the recorded diagnostics from the original comparison. The fresh CLI probe preserves the C242 warning on the valid configured call and the expected warning after restoration. Backing agrees on all 393 core commands. [Pinned product results](published/replay-pinned.json) [Legacy comparison](published/replay-legacy-comparison.log) [Fresh CLI](published/replay-cli-diagnostics.log) [Backing check](published/replay-command-backing.log)

## Callback arity review

[Review of #3069](https://github.com/bitwisecook/tcl-lsp/pull/3069#discussion_r4952238181) found that standalone dict callbacks inherited the outer ensemble's usage prefix. Fresh red products at `351fe19db` match 2/10 comparisons. The native controls also pin the legacy dict get and dict for usage suffixes. `580e67b41` captures the visible invocation prefix at the native member and keeps callback execution independent. Both products match the first 20 focused comparisons.

Execution enter and leave traces also exposed the active rewrite before and after native dispatch. The expanded red control at `0df920dd6` matches 6/10 comparisons, with the four standalone mismatches in the supported releases. `bcfbe4dc5` scopes those callbacks and merges `c9321c731`. Fresh products match all 30 comparisons covering nested command usage, trace callbacks, ordinary dict configuration and the cancellation inline-stack control. Refreshed local gates are running on `codex/2.2.8-10-3040-review`. [Control](review/dict_callback_usage.tcl) [Initial red](review/callback-red.json) [Trace red](review/callback-trace-red.json) [Final comparison](review/callback-trace-green.json)

Both review gates passed on `bcfbe4dc5`, including all 30 smoke tests and agreement for all 393 core commands. Published [PR #3069](https://github.com/bitwisecook/tcl-lsp/pull/3069) at `77aad4165` with disjoint `rust` `d2c967d87` merged under whiteboard Q05.5. The callback review thread is resolved. [Exact CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49899792315) and renewed review are pending. [Rust gate](review/rust-check-bcfbe4dc5.txt) · [Prep-pr](review/prep-pr-bcfbe4dc5.txt)

## Restoring member selection

[Review of `77aad4165`](https://github.com/bitwisecook/tcl-lsp/pull/3069#discussion_r4952962306) found that the standalone stored an empty `-subcommands` list as a zero-member restriction. The new assertion at `5a65e31c1` first restricts dict to `size`, clears the restriction, then checks the empty query value and a successful `dict get`. Fresh standalone binaries fail on all four pins with `dict`. `743a1eb5d` normalises the empty restriction in the option adapter that serves both creation and configuration. Fresh standalone matches all 15 config, callback and cancellation comparisons. Both local gates are being refreshed. [Red output](review/restore-members/subcommands-reset-red.log) [Green comparisons](review/restore-members/subcommands-reset-green.json)

On 20 December, `aef741581` merged `rust` `fdeecbe76` on the dict review branch. The variable- and registry-side upstream changes integrated cleanly. The exact `make rust-check` passed, including all 393 command backings. Prep-pr is running before the next update to PR #3069. [Rust gate](review/restore-members/rust-check-aef741581.txt)

Both exact local gates passed on `aef741581`, including all 30 smoke tests. PR #3069 now publishes that head. The review thread about restoring member selection is resolved. Fresh product replay is running alongside exact-head CI and review. [Smoke gate](review/restore-members/prep-pr-aef741581.txt) [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50616955507) [Review request](https://github.com/bitwisecook/tcl-lsp/pull/3069#issuecomment-7885503295)

## Current pinned replay

Fresh TclVM and standalone at `aef741581` match 38 of 40 pinned comparisons by stdout, stderr and exit status. This covers built-in dict configuration, member selection reset, callback arity, and cancellation in the compiled inline stack. The two archived Tcl 8.4 namespace-refusal differences match their prior evidence. The fresh CLI diagnostic run reports W001 at 13:34 for the intentionally invalid call after restoring the map. The valid configured call at 11:24 passes C242. [Pinned comparison](review/restore-members/aef741581-pinned.json) [Fresh CLI](review/restore-members/aef741581-cli-diagnostics.log) [Binary hashes](review/restore-members/aef741581-products.sha256)

## Scoped TclVM usage

The [exact-head review](https://github.com/bitwisecook/tcl-lsp/pull/3069#discussion_r4992650974) found that an inner qualified dict member and a callback returning matching custom error text both had their results rewritten. The shared fail-first fixture at `ac8cc438b` reproduces both on freshly built TclVM `aef741581` on Tcl 8.5 through 9.1. The standalone runner agrees with the pinned Tcl results. [Fail-first replay](review/invocation-scope/pinned-red-aef741581.log)

The correction at `92323a810` supplies the replaced invocation prefix directly to the TclVM native dict member. The argument-vector identity keeps nested invocations independent. The fresh TclVM build and the prior fresh standalone build match all 30 expanded callback, config and cancellation comparisons. The standalone source is identical between those commits. Both local gates are being refreshed. [Green matrix](review/invocation-scope/pinned-green-92323a810.json)

A separate control maps a Tcl procedure into an ordinary user ensemble and into dict. The valid call through dict returns the expected value. For a wrong argument count, TclVM displays the procedure tail for both ensembles, while C and standalone display the ensemble prefix. This appears in the ordinary user ensemble as well as the configured dict map on Tcl 8.5–9.1. The current arity correction only changes the native dict member adapter. [Control](review/invocation-scope/ensemble-procedure-arity-control.tcl) [Pinned output](review/invocation-scope/ensemble-procedure-arity-control.log)

The review revision at `3b502d754` is saved as [three commits](review/invocation-scope/review-wip.mbox), based on published `aef741581`. Clippy required a distinct name for the rewritten target arguments. Finish both gates before pushing the review revision to PR #3069.

The exact Rust gate passed on `3b502d754`, with all 393 command backings in agreement. Prep-pr is running before publication of the review revision. [Rust gate](review/invocation-scope/rust-check-3b502d754.txt)

Both exact local gates passed on `3b502d754`, including 30 smoke tests. That revision is published to both chunk 10 branches for PR #3069. The callback arity thread is resolved. Fresh exact products, CI, and renewed review are running. [Smoke receipt](review/invocation-scope/prep-pr-3b502d754.txt) [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50623786514) [Review request](https://github.com/bitwisecook/tcl-lsp/pull/3069#issuecomment-7886505574)

Fresh exact products at `3b502d754` match 38 of 40 comparisons across the pinned Tcl releases. The two legacy Tcl 8.4 namespace-refusal diagnostics remain identical to their archived product results. The fresh CLI flags W001 only at 13:34 for the intentionally invalid call after restoring the map. [Pinned comparisons](review/invocation-scope/3b502d754-pinned.json) [Fresh CLI](review/invocation-scope/3b502d754-cli-diagnostics.log) [Product hashes](review/invocation-scope/3b502d754-products.sha256)

## Configured dict prefixes

[Exact review](https://github.com/bitwisecook/tcl-lsp/pull/3069#discussion_r4992908889) found that an implementation prefix with a fixed argument needs the native usage text. Fresh products at `3b502d754` reproduce the incorrect prefix on both runtimes. Tcl 8.5–9.1 retain the implementation usage when a map prepends a fixed word. Tcl 8.6–9.1 do the same for `-parameters`. The simple remapped call continues to show the ensemble usage. The shared file and stdin control is pinned in `435c0172f`. [Red replay](review/inserted-prefix/dict-inserted-prefix-3b502d754-red.log)

The correction at `1f4fe3f6c` retains native usage when the rewrite inserts arguments beyond the command word. Fresh TclVM and standalone builds match all 30 configuration, callback and cancellation comparisons. Qualified native names remain as configured, and a one-word mapping still uses the source ensemble prefix. The exact release gates are pending. [Green matrix](review/inserted-prefix/dict-prefix-pinned-1f4fe3f6c.json) [Product hashes](review/inserted-prefix/dict-prefix-products-1f4fe3f6c.sha256) [Saved review commits](review/inserted-prefix/review-wip.mbox)

Both exact local gates passed at `1f4fe3f6c` with all 30 smoke tests and agreement for all 393 core command backings. The complete refreshed product and diagnostic replay is running before updating the PR. [Rust gate](review/inserted-prefix/rust-check-1f4fe3f6c.txt) [Prep-pr](review/inserted-prefix/prep-pr-1f4fe3f6c.txt)

The full refreshed replay on `1f4fe3f6c` matched 38 of 40 executions and preserved both archived Tcl 8.4 ensemble-refusal traces. All supported-release executions matched. The fresh CLI has one W001 on line 13 after restoring the original map. The mapped `dict audit_value` call produces no W001 while it is available. [Product transcripts](review/inserted-prefix/replay-pinned.json) [Product hashes](review/inserted-prefix/replay-products.sha256) [Fresh CLI](review/inserted-prefix/replay-cli-diagnostics.log)

## Mapped procedure bodies and live configuration

Exact review at `bc3967f3d` found a standalone `dict` usage prefix surviving into a mapped Tcl procedure's body, and a no-op configuration clearing compiled-callback semantics at every later call. The shared file/stdin test at `ea6d80998` reproduces both. TclVM already scopes the inner procedure usage and reproduces the extra callback error frame after no-op configuration or restoration. [Mapped procedure review](https://github.com/bitwisecook/tcl-lsp/pull/3069#discussion_r4993154548) [Live configuration review](https://github.com/bitwisecook/tcl-lsp/pull/3069#discussion_r4993154550) [Five-pin fail-first output](review/live-configuration/dict-reconfigured-red.log)

The additional Tcl 8.6 control changes an unrelated map member. C Tcl keeps compiling the selected `for` member, also when called by its unique prefix. The standalone runtime can use the actual mapped target. TclVM's source compiler matches the shipped ensemble binding across the entire map, and would need a separate per-member binding proof to compile a genuinely altered map. [Control](review/live-configuration/dict-error-configuration-explore.tcl) [C result](review/live-configuration/dict-error-C-86.out) [TclVM result](review/live-configuration/dict-error-vm-86.out) [Standalone result](review/live-configuration/dict-error-runtime-86.out)

The checkpoint `c524f716a` limits the standalone rewrite to the target's argument check and uses the current one-word registered map target with literal source words. Both runtime binding guards recognise the complete shipped configuration after no-op configuration or restoration. The exact candidate replay and release gates remain pending. [Pushed candidate](https://github.com/bitwisecook/tcl-lsp/tree/c524f716a)

Both fresh products at `c524f716a` matched the ten file/stdin comparisons of the shared procedure and no-op/restoration regression. Standalone also matched the broader live-map control on every pin. The standalone full suite then found a Rust stack overflow in the existing bounded unknown-cycle test. The candidate's recursive procedure body call needs to preserve its stack budget, and the follow-up unit check is running. [TclVM replay](review/live-configuration/dict-reconfigure-tclvm-green-c524f716a.log) [Standalone replay](review/live-configuration/dict-reconfigure-standalone-green-c524f716a.log) [Wider control](review/live-configuration/dict-live-target-standalone-c524f716a.log) [Bounded recursion failure](review/live-configuration/standalone-recursion-red-c524f716a.log)

At `b4564f107`, the standalone procedure suspends usage without adding a native call-stack frame. All 1,041 standalone tests, including bounded unknown recursion and unbounded procedure recursion, pass. The changed-map extension at `5cb8ac039` verifies the replacement member and a default member by exact name and unique prefix. Both products tested on all five pins matched all 20 output, error and status rows. [Standalone suite](review/live-configuration/standalone-full-b4564f107.txt) [Changed-map replay](review/live-configuration/dict-reconfigure-both-5cb8ac039.json)

The steward approved [TclVM per-member compiler binding for configured ensembles](../3005/chunk-10/dict-ensemble-compiler-binding.md) as a separate follow-up under Q10.8. A separate direct invocation control at `735528f23` confirms a configured dict target's own argument error uses the ensemble prefix in Tcl and standalone. TclVM's initial mapped-procedure result used the procedure name. [Fail-first arity control](review/live-configuration/dict-mapped-proc-arity-red.log)

The release-gated control at `1cb653227` verifies the mapped procedure's own argument rejection alongside its body. TclVM uses the scoped ensemble words only for that exact argument vector, so a nested qualified dict call preserves its own usage. The rebuilt products matched all 20 file/stdin comparisons of the final regression and 48 of 50 overall, preserving both archived Tcl 8.4 ensemble-refusal differences. [Final focused outputs](review/live-configuration/dict-reconfigure-both-1cb653227.json) [Full pinned output](review/live-configuration/dict-all-pinned-1cb653227.json) [Product hashes](review/live-configuration/dict-reconfigure-products-1cb653227.sha256) [Separate compiler follow-up on #3005](https://github.com/bitwisecook/tcl-lsp/issues/3005#issuecomment-7887823577)

The original procedure-arity scope control was re-run with the `1cb653227` products. Both runtimes match Tcl for a procedure mapped by built-in `dict`, including arity and a valid supplied argument. In the ordinary user ensemble using that same procedure, TclVM still shows the existing procedure tail where C and standalone show the ensemble prefix. Q10.7 records this separate ordinary-ensemble behaviour. [Current scope control](review/invocation-scope/procedure-scope-1cb653227.log)

Focused Clippy passed for TclVM, the shared owner and standalone with the engine feature using the repository's lint flags on `1cb653227`. The full release gate run follows the focused checks. [Clippy receipt](review/live-configuration/dict-reconfig-project-clippy-1cb653227.txt)

The exact workspace `make rust-check` at `1cb653227` passed, including the TclVM and standalone agreement for 393 registry command backings. The exact `prep-pr` is running. [Rust gate](review/live-configuration/rust-check-1cb653227.txt)

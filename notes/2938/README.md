# #2938 parse-fault frame endpoints

A standalone TclVM runner linked against the current #2941 build reproduced the first-command `uplevel` and `eval` frame gap in the [C164 control](../2172/group11/vm-empty-prefix.tcl). The runner selects the release profile, injects `BytecodeCompileService::for_profile` and evaluates each archived script. The #2941 patch works on array names and uses the existing parser and frame code.

The [parse-error matrix](../2172/group11/parse_error_frames.tcl) and [nested frame controls](../2172/group11/frames.tcl) matched Tcl 8.4–9.1. In the [endpoint matrix](../2172/group11/endpoints2.tcl), the 28 rows on each release agree after removing the omitted `uplevel` body frame from the comparison. The error message and quoted command text agree byte for byte. Recheck the endpoint controls on a fresh build of the issue's own worktree before updating C27.

For [C163](../2160/group12/einfo4.tcl), running the archived procedure inside a top-level `catch` gives `(procedure "t4" line 5)` in Tcl 8.4.20 and 8.5.19 and line 2 in the VM runner. The [single-loop control](../2160/group12/einfo5.tcl) reports line 3 in both. Recheck the exact file-run frames with `tclvm` and the standalone runtime before changing the procedure-line owner.

The new VM CLI test `a_body_that_fails_to_parse_keeps_its_eval_or_uplevel_frame` ran against the baseline harness and exited 101 at the missing Tcl 8.4 `uplevel` frame. The archived control also covers `eval`, a malformed command after a complete command and a procedure body. Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 each return the expected frame suffixes.

The new lexer regression `a_nested_fault_ends_the_frame_at_the_release_selected_byte` failed to compile against the baseline with E0599. The candidate exposes the fault through `ParseCut::fault`, applies the release's endpoint through `ParseFault::frame_end` and carries the fault into compiler and standalone-runtime error frames. The VM candidate also uses the existing body-frame formatter when `eval` or `uplevel` fails before starting a body activation. Product verification and gates are pending.

The candidate lexer module passed all eleven parse-cut tests in a standalone Rust test binary. The 8.4 procedure control expects `(compiling body of proc "p", line 1)`, while 8.5–9.1 expect `(procedure "p" line 1)`, as recorded from the pinned interpreters.

## C163 reduction

In the [nested-loop control](repros/c163-nested-loop.tcl), `error example` precedes an empty inner `foreach` in the outer body. Native Tcl reports procedure line 3 on all five releases. The exploratory TclVM runner reports line 2 with the same message and command text. The [single-loop control](repros/c163-single-loop.tcl) reports line 3 in both. A procedure bytecode dump shows the single loop emitted inline and the nested example emitted as a runtime invocation marked `ReleaseCompiled`. That invocation runs the body as a separate script. Its body-relative line must be translated to the procedure's line before the procedure frame is logged. The original `einfo4.tcl` and `einfo5.tcl` remain the exact reports for product rechecks.

The VM runner using the file-entry path also matched the failure reported for einfo4.tcl. Tcl 8.4.20 and 8.5.19 report line 5 and the VM reports line 3. The same comparison was byte-identical for the einfo5.tcl control and for the later releases. The [new VM CLI regression](repros/c163-procedure-lines.tcl) adds a compiled caller with simple, nested, and continue-then-error loops. The five references agree on procedure lines 3, 3 and 5. The baseline regression exited 101 with VM lines 3, 1 and 1. The candidate carries the body's existing word line through the VM's nested-script line metadata. The fresh product replay is pending.

The exploratory baseline comparison settled all 55 CLI/LSP diagnostics pairs. The VM prototype linked with baseline bytecode metadata matched all 45 exact and control case/release pairs selected for C163 and C164. The initial versions of both regression tests passed against that prototype. [Multiline list](repros/c163-multiline-list.tcl) and [word-location](repros/c163-word-location.tcl) controls distinguish the loop body's actual start from the command start and check line-continuation handling on all five native releases. The full compiler and runtime rebuild will check those positions with the candidate bytecode metadata.

The fresh integrated TclVM at `80c698726` reproduced both families. All 65 CLI and settled LSP profile comparisons agreed. The original `einfo4.tcl` differed on Tcl 8.4 and 8.5, and the empty-prefix and both endpoint fixtures missed the body frame on all five references. The original `einfo5.tcl`, valid-prefix, and leading-line controls agreed. Replaying from the parse-fault worktree is still required.

## Fresh issue-worktree baseline

The same 65 diagnostic comparisons agreed from fresh rust `be00f1758` in the #2938 worktree. C164's first-command `eval` and `uplevel` frame differs in all 15 combinations of the exact script and the two endpoint matrices. The nested-frame, valid-prefix and leading-line controls agree on all five releases. C163's original `einfo4.tcl` differs on Tcl 8.4.20 and 8.5.19. The nested-loop, procedure-line, multiline-list and word-location controls differ on all five releases. The original `einfo5.tcl` and the single-loop reduction agree in the VM.

The standalone runtime agrees on the caught errors and successful controls except for the backslash-continuation case in `c163-word-location.tcl`. It reports procedure line 2 for `preceded`, where all five Tcl references report line 3. Its quoted-word control already reports line 3. The VM baseline reports lines 2 and 1 respectively. The standalone example renders its own uncaught-error prefix, so compare the original uncaught `einfo4.tcl` and `einfo5.tcl` stderr directly with `tclvm` and use the caught reductions for cross-engine error text.

Build `tcl`, `tcl-lsp-server` and `tclvm` with `cargo build --locked -p tcl-cli -p tcl-lsp-server -p tcl-vm-cli`, and `run_script` with `cargo build --locked --manifest-path runtime/rust/Cargo.toml --features engine --example run_script`. For each release run `tclsh${release} "$case"`, `tclvm --tcl-version "$release" "$case"` and `run_script --quiet --tcl-version "$release" "$case"`. Run the CLI and LSP diagnostics with `.claude/skills/tcl-probe/tcl_probe.py diag --require-fresh --show-suppressed` and the matching release profiles.

## Fresh candidate

Fresh `9577da085` passes all 65 CLI/settled LSP pairs and all 65 TclVM comparisons of stdout, stderr and exit status. The exact uncaught `einfo4.tcl` and `einfo5.tcl` runs and both parse-error endpoint matrices now agree across all five references. The standalone runtime also passes 56 comparable results. Its five continued-body results still differ at the procedure line, with the quoted control unchanged. This is tracked as C230 with a [repro on the existing runtime frame issue #3008](https://github.com/bitwisecook/tcl-lsp/issues/3008#issuecomment-7699335118). TclVM covers both body positions in the #2938 replay.

The standalone runtime also matches all ten original `einfo4.tcl` and `einfo5.tcl` runs through `catch {source report.tcl} result`, comparing the completion code, result and full `::errorInfo` when it errors. The full VM CLI `script_errors` suite passed ten tests, including both new regressions.

The clean candidate `b4633cb23`, based on `rust` `9e1c5040d`, repeated all 65 CLI and settled LSP pairs and 65 TclVM comparisons with the same results. All diagnostic code and position snapshots match the fresh baseline. The touched workspace crate suites passed 14,791 tests and doctests with seven existing manual tests ignored. The standalone runtime passed 1,050 tests and doctests. Both WebAssembly coroutine checks ran. The paired parser tests use the pinned Tcl source tree and its matching built `tclsh`, including Tcl 9.0.5. The commands ran in sequence.

```sh
cargo test --locked -p tcl-vm-cli --test script_errors
cargo test --locked -p tcl-lexer -p tcl-bytecode -p tcl-registry -p tcl-compiler -p tcl-vm -p tcl-vm-cli
cargo test --locked --manifest-path runtime/rust/Cargo.toml --features engine
```

The lint pass prompted two follow-up commits. They move source location forwarding into the generic substitution emitter and change how the test constructs the same expected bytes. The focused tests and repository gates are being rerun at `b65515399`.

All ten focused VM CLI tests passed at `b65515399`. The owner contract then rejected the lexer endpoint because the checker read `pub const fn` as a constant declaration. Candidate `cc58feb12` recognises public const methods, and all twelve tests in `cargo test --locked -p xtask owner_resolution` passed. `make rust-check` and `make prep-pr` passed at this head, including all 30 Rust smoke tests. [PR #3022](https://github.com/bitwisecook/tcl-lsp/pull/3022) targets `rust`. CI, review and the merged-build replay are pending.

## Review regression

The [review fixture](review/direct-eval-loop.tcl) runs a runtime-fallback `foreach` inside a literal `eval` body in a procedure. All five pinned Tcl versions print the `foreach` body frame and report `("eval" body line 2)`. Fresh rust `9e1c5040d` keeps the eval line at 2 but omits the `foreach` frame on Tcl 8.6–9.1. The exact PR head `cc58feb12` omits that frame and reports eval line 3 on those three releases. The focused regression exited 101 at Tcl 8.6 and compares the whole trace on every release. [Review thread](https://github.com/bitwisecook/tcl-lsp/pull/3022#discussion_r4914381336)

Candidate `14e424dbc` uses the existing fold boundaries to recognise that the `eval` body is a separate Tcl compilation unit. It keeps the runtime loop's own error frame and reports eval line 2. All eleven VM CLI error tests pass, including the compiled procedure loop controls, and the fixture's full stdout matches Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. A native build of Tcl 8.6.14 from the `core-8-6-14` tag, the version used in review, prints the same full trace. Full product replays, crate suites and pre-push gates are running.

The fresh follow-up binaries passed all 65 original and five review CLI and settled LSP comparisons. TclVM matched the corresponding 70 execution results and the additional Tcl 8.6.14 reference. The standalone runtime matched all five review results and 56 of 61 comparable original results. The five continued-body results retain the exact C230 difference. The compiler and TclVM CLI suites passed 10,764 tests and doctests. Both local gates passed, including all 30 smoke tests. Commit `14e424dbc` is on [PR #3022](https://github.com/bitwisecook/tcl-lsp/pull/3022). [Re-review request](https://github.com/bitwisecook/tcl-lsp/pull/3022#issuecomment-7703798533)

Re-review of `14e424dbc` is clean and the verified review thread is resolved. [Review receipt](https://github.com/bitwisecook/tcl-lsp/pull/3022#issuecomment-7703932811)

## Merged verification

[PR #3022](https://github.com/bitwisecook/tcl-lsp/pull/3022) merged at `e3cdf459a` with 32 successful CI checks. A clean worktree build of the merge passed all 65 original and five review comparisons with fresh CLI and settled LSP diagnostics. TclVM matched all 70 native outcomes and the complete Tcl 8.6.14 review trace. The standalone runtime matched 56 of 61 comparable original outcomes, all five review outcomes, and the ten sourced captures of `einfo4.tcl` and `einfo5.tcl`. The five continued-body procedure positions are tracked as C230 in [#3008](https://github.com/bitwisecook/tcl-lsp/issues/3008).

`cargo test --locked -p tcl-lexer parse_cut` and `cargo test --locked -p tcl-vm-cli --test script_errors` passed 11 tests each on the merged build. The complete rerun used `tcl_probe.py diag --require-fresh --show-suppressed`, settled language server diagnostics, and Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. [Issue verification and closure](https://github.com/bitwisecook/tcl-lsp/issues/2938#issuecomment-7704562948)

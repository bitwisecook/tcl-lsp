# W140 inside command substitutions

The [exact report](repros/exact.tcl) contains one statement-level evaluation and two command substitutions. Run each line separately to observe the three missing-child errors, since the first error would stop the complete script. The [procedure form](repros/proc.tcl) also raises `could not find interpreter`. The [uncalled creator](repros/uncalled-creator.tcl) and [no creator](repros/no-creator.tcl) come from the earlier #2289 investigation. [#2911](https://github.com/bitwisecook/tcl-lsp/issues/2911)

Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 agree on all cases. Creating the child before evaluation works, including when creation supplies the path argument. Creating it after the evaluation or deleting it beforehand raises the missing-child error. A skipped deletion leaves the child available, including deletions in the right operand of a short-circuited expression. Child paths are relative to the enclosing interpreter, and the empty and whitespace-only paths select the current interpreter. Tcl also executes the replacement `interp` procedure without an interpreter lookup. [140 Tcl results](tcl-reference.json)

Run the cases from the ordinary issue worktree. Set `repro` to a fixture in [repros](repros) and repeat with `release` set to `8.4`, `8.5`, `8.6`, `9.0` and `9.1`.

```sh
export CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_TEST_OPT_LEVEL=1
cargo clean
cargo build --locked -p tcl-cli -p tcl-lsp-server
probe=.claude/skills/tcl-probe/tcl_probe.py
bin="$CARGO_TARGET_DIR/debug"
python3 "$probe" diag "$repro" --tcl-bin "$bin/tcl" --dialect "tcl$release" \
  --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$repro" --server-bin "$bin/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
"tclsh$release" "$repro"
```

## Fresh product baseline

The clean build at `rust` `2a6f742b1` reports only the statement-level W140 at CLI 1:13 and LSP 0:12 on all five profiles. The two substitution sites, procedure witness, quoted and expression forms, and other missing-child witnesses are silent. All valid controls stay quiet. CLI and settled LSP agree on all 85 case and profile pairs. [Baseline comparisons](baseline.tsv)

The original and follow-up upstream #2289 files remain clear of W140. The separate uncalled-creator control still warns at CLI 5:13 and LSP 4:12. Each of these three controls passed on all five profiles. [Upstream revisions](../rc-external-inventory.md)

The compiler regression failed first on the exact script. It returned line 1 where the test expects lines 1, 2 and 3. It checks whole-file and per-item analysis before comparing against those expected lines. The LSP regression also failed on the exact script. It only returned the range 0:12–0:20 and missed the ranges on lines 1 and 2.

```sh
cargo test --locked -p tcl-compiler --lib \
  w140_tracks_interpreter_evals_inside_command_substitutions_2911
cargo test --locked -p tcl-lsp-server --test e2e \
  diagnostics::w140_marks_interpreter_paths_inside_command_substitutions_2911 -- --exact
```

After the C188 merge, a clean build at `b58cd0e25` also stays quiet on the two short-circuit controls across all five profiles. Both programs print `VALUE`, with empty stderr and exit 0. [Short-circuit baseline](short-circuit-baseline.tsv)

## Creation controls

The first candidate emitted an extra W140 if the earlier creation was in an empty-path `interp eval`, a `catch` body, or a selected `if` arm. Each exact script prints `VALUE` and exits 0 on all five Tcl releases. Routing nested eval bodies through the existing interpreter handlers and carrying possible creations from conditional body walks cleared those 15 warnings.

The second candidate emitted W140 when a computed interpreter path created a child. That script prints `child` and `VALUE` on all five references. The creation now records the existing interpreter uncertainty fact when its parent is unresolved. [Failing candidate comparisons](creation-control-red.tsv)

## Candidate verification

Fresh CLI and settled LSP builds based on `b58cd0e25` report all three exact sites across the five Tcl profiles. CLI positions are 1:13, 2:20 and 3:19. Settled LSP positions are 0:12, 1:19 and 2:18. The procedure, quoted word, braced expression and relative-child forms warn at the expected sites. All valid controls stay quiet, including the four additional creation cases and both short-circuit cases.

The 115 product comparisons agree with the reference cases. All 15 earlier #2289 comparisons are unchanged. Other CLI and settled LSP diagnostics are unchanged across the 95 fixtures and profiles captured on the two fresh baseline builds. [Candidate comparisons](candidate.tsv)

## Pull request

The compiler suite passed 10,715 tests and the language-server suite passed 2,547 tests. Each suite has six existing ignored tests. `make rust-check` and `make prep-pr` passed on `2b14ffcfa`, including all 30 smoke tests. A fresh build of the same Rust source repeated all 115 exact and control comparisons and all 15 earlier #2289 checks. [PR #2927](https://github.com/bitwisecook/tcl-lsp/pull/2927)

```sh
export CARGO_PROFILE_TEST_DEBUG=0 TCL_LSP_REQUIRE_TCLSH=1 TCL_REQUIRE_WASM_LINK=1
cargo test --locked -p tcl-compiler
cargo test --locked -p tcl-lsp-server
make rust-check
make prep-pr NPROC=4
```

## Review controls

The review identified two ways an interpreter can be created before `interp eval` runs. Every pinned Tcl prints `1` when a later argument creates the child, and when a braced condition in a nested command creates it. A skipped creation in that later argument raises the missing-child error. [Argument order](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4901443237) [Braced condition](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4901443241)

The extra deletion controls confirm that `if {1} {interp delete child}` and `catch {interp delete child}` leave the child missing. A skipped deletion still lets the eval print `VALUE`. A clean build of `rust` `b58cd0e25` emits W140 at CLI 3:13 and LSP 2:12 for both taken deletions on all five profiles. The other four bracket cases are quiet on this build. [Repros](review-repros) [Tcl results](review-tcl-reference.json) [Fresh rust baseline](review-rust-baseline.tsv)

The clean PR-head build at `2b14ffcfa` confirmed both review reports on all five profiles. The later-argument case reports W140 at CLI 1:19 and LSP 0:18. The braced-condition case reports it at CLI 1:53 and LSP 0:52. Both previously reported taken deletions are silent on that head. The skipped deletion remains quiet, and the skipped creation still warns. All three new compiler regressions failed for the expected reasons. The earlier substitution regression passed. [Fresh PR-head comparisons](review-pr-head.tsv)

```sh
cargo test --locked -p tcl-compiler --lib _2911
```

The initial CI run could not complete its test shard after the runner lost communication. The review follow-up will need green CI and clean review on its own head. [Initial CI shard](https://github.com/bitwisecook/tcl-lsp/actions/runs/49044835541/job/150859651122)

The review candidate retains the path word for the warning range and uses the argument execution position for the existence check. Braced conditions and nested command invocations share the existing positioned syntax. Registry clause selection distinguishes taken bodies from skipped ones. The four compiler regressions and all 160 fresh product comparisons passed, including the 115 previous cases, 15 earlier #2289 checks and 30 review controls. [Review candidate comparisons](review-followup.tsv)

The review candidate passed 10,718 compiler tests, 1,487 registry tests and 2,547 language-server tests. The first language-server run observed an extra semantic-token refresh after a cancelled request. The focused rerun and then the full suite passed without test changes. The pre-PR gates were restarted after the protected-body control exposed one more execution-order case.

## Protected-body control

A nested catch returns control after an error. If the child deletion follows the error, Tcl prints `VALUE` and exits 0. If the deletion comes first, the last eval raises `could not find interpreter` and Tcl exits 1. Both outcomes hold on all five pinned Tcl releases. [Error before deletion](review-repros/abort-before-delete.tcl) [Deletion before error](review-repros/delete-before-abort.tcl)

The fresh review candidate on the Tcl 9.0 profile reports W140 for both scripts at CLI 3:19 and settled LSP 2:18. The new compiler regression failed at the same read in the first script. The updated walk records the protected body entry and treats later commands as possible effects because an earlier command can stop the body. All five focused compiler regressions pass with this change. Fresh CLI and settled LSP stay quiet when the error comes first. They give W140 at 3:19 and 2:18 respectively when the deletion runs first. All ten protected-body comparisons agree with Tcl. The same build repeated all 160 earlier comparisons with unchanged results. The updated candidate passed 10,719 compiler tests, 1,487 registry tests and 2,547 language-server tests. The follow-up at `4ac89f9ae` repeated all 170 product comparisons, passed both compiler and LSP suites again, and passed `make rust-check` and `make prep-pr` with 30 smoke tests. The two review threads have replies and a follow-up review was requested on the new head. The CI and Performance workflows passed on this head. [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49062035752) [Performance](https://github.com/bitwisecook/tcl-lsp/actions/runs/49062035721) [Protected-body comparisons](protected-body.tsv) [Review request](https://github.com/bitwisecook/tcl-lsp/pull/2927#issuecomment-7665215436)

## Definite deletion after conditional creation

The follow-up review identified a missing warning after a definite `interp delete` follows a possible `interp create`. The five pinned Tcl releases exit 1 on both the selected `if` and successful `catch` creations followed by a deletion. When one eval comes before the deletion and one after, Tcl prints `1` before reporting the missing interpreter. Re-creation, a skipped deletion, an uncalled deleting procedure and a creator called after deletion all print `1` and exit 0. [Review](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4902193876) [Exact repro](review-repros/definite-exact.tcl) [Tcl results](definite-delete-tcl-reference.json)

Fresh binaries from the current PR head `4ac89f9ae` miss W140 on the exact one-line repro, the caught creation and the eval after deletion in the two-eval control. The exact path is at CLI 1:62 and settled LSP 0:61. The caught creation expects CLI 3:19 and LSP 2:18, and the two-eval case expects CLI 4:19 and LSP 3:18. The four successful controls stay quiet on all profiles. [Fresh PR-head comparisons](definite-delete-pr-head.tsv)

The compiler regression first failed with no W140 for the exact review case. After the interpreter walk carried definite load-time deletions into the existence check, all six focused regressions passed. The new candidate warns only at the final eval in the two-eval control. All 35 new CLI and settled LSP comparisons agree with Tcl 8.4–9.1, and all 170 earlier comparisons match their prior evidence. [Fresh candidate comparisons](definite-delete-candidate.tsv)

```sh
cargo test --locked -p tcl-compiler --lib _2911
```

The follow-up is on PR #2927 at `5fd5a84d7`. The compiler, registry, and language-server suites passed 10,720, 1,487, and 2,547 tests. The compiler run was repeated with a writable test temp directory after two sidecar tests could not create fixtures. Both pre-PR gates passed, including the 30 smoke tests. The smoke-tier binaries repeated all 35 new comparisons with the same positions and outcomes. The review thread has a reply, and a new review is requested on this head. [Review reply](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4902616411) [Review request](https://github.com/bitwisecook/tcl-lsp/pull/2927#issuecomment-7666779065) [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49072133582) [Performance](https://github.com/bitwisecook/tcl-lsp/actions/runs/49072133560)

## Standalone protected script

Review of `5fd5a84d7` identified a W140 when a standalone `catch` catches an error before its written deletion. The exact script prints `1` and exits 0 on every pinned Tcl. The direct creation, skipped deletion and nested catches have the same result. A deletion before the error, a deletion after the enclosing catch, and a deletion preceded by a comment each leave the child missing. `try` has the same outcomes on Tcl 8.6–9.1. Tcl 8.4 and 8.5 reject `try`. [Review finding](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4902633451) [Exact repro](standalone-protected/exact.tcl) [45 Tcl reference runs](standalone-protected/tcl-results.json)

CI passed on `5fd5a84d7` with 31 successful jobs and 15 skips. The standalone catch review thread remains open. [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49072133582)

Fresh products at `5fd5a84d7` report the exact false W140 at CLI 1:89 and settled LSP 0:88 on Tcl 8.4–9.1. The direct creation, nested catches and supported `try` case also warn where Tcl prints `1`. The deletion-first, leading-comment and post-catch deletion controls warn at the expected final reads. The Tcl 8.4 and 8.5 `try` probes are version controls for W002. [45 fresh CLI and settled LSP comparisons](standalone-protected/pr-head.tsv)

The compiler regression failed on the exact review script. It recorded W140 on the final eval where the test expects silence. The local follow-up uses the existing protected-script timing rule in the standalone body walk as well as the substitution walk.

```sh
cargo test --locked -p tcl-compiler --lib w140_standalone_protected_body_can_stop_before_deletion_2911
```

All seven focused regressions pass with the common protected-script timing. Fresh CLI and settled LSP stay quiet for the exact catch, direct creation and nested catch cases on all five profiles. They warn for the three deletion controls and the supported `try` deletion-first case. The four `try` cases on Tcl 8.4 and 8.5 retain W002 at the unavailable command. All 45 new checks and 205 earlier comparisons passed. [Fresh candidate comparisons](standalone-protected/candidate.tsv)

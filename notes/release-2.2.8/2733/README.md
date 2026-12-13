# Completion in nested executable bodies

[#2733](https://github.com/bitwisecook/tcl-lsp/issues/2733) reported missing subcommand completion inside `set c [clock s]`, with the cursor just after `s`. The same-line and multiline examples, both screenshot transcriptions, the secondary `string` and `HTTP::` cases, and the inert-data and rebound-head controls are in [repros](repros). [Screenshot transcription](https://github.com/bitwisecook/tcl-lsp/issues/2733#issuecomment-7481097740)

The audit is checking the four remaining Tcl contexts from the 2.2.7 re-check. Each puts the cursor just after `le` in `string le` inside a procedure in `namespace eval`, a `switch` arm, a `catch` body or an `oo::class` method. The ordinary procedure and file-scope versions are controls. The five Tcl interpreters print `3` for each Tcl case that they support. Tcl 8.4 and 8.5 reject `oo::class`, and stock Tcl rejects the iRules `when` head. The completion expectations for those iRules files come from the iRules registry. [Tcl reference runs](tcl-reference.json)

The earlier #2768, #2770 and #2849 work is merged. GitHub lists no assignee and no open PR for the remaining contexts. The new issue worktree starts at `rust` `b58cd0e25`. [2.2.7 verification](https://github.com/bitwisecook/tcl-lsp/issues/2733#issuecomment-7621885015)

All five Tcl releases print `3` for the inline switch form and `local` when the namespace defines its own `string` command. The replacement `catch` and `switch` commands each print `ignored`, leaving their braced arguments unevaluated. Every control exits 0 with empty stderr. These controls distinguish the registry completion from a local `length` procedure offered as an ordinary command. [Additional Tcl controls](control-tcl-reference.json)

Build both products in the issue worktree. Run the CLI diagnostic probe with suppressed rows shown, then open the same fixture in an isolated LSP workspace. Use string detail `Return number of characters.` to distinguish the registry item from a user procedure with label `length`. For the reporter's iRules fixtures, use language ID `tcl-irule` and the needle `clock s` for the `scan` and `seconds` positions.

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
python3 "$probe" lsp completion "$repro" --server-bin "$bin/tcl-lsp-server" \
  --language-id "tcl$release" --at 'string le' --offset 9 --require-fresh --json
"tclsh$release" "$repro"
```

## Fresh baseline on rust `b58cd0e25`

All 58 cases used fresh CLI diagnostics, settled LSP diagnostics and completion after diagnostics settled in the same LSP session. The `length` item at 2:28 in the namespace case points to the local procedure and has detail `(no args)`. The braced switch arm at 1:22, the inline switch arm at 0:30 and the catch body at 1:19 miss the `string length` item on all five profiles. The method at 2:25 misses it on Tcl 8.6–9.1. Tcl 8.4 and 8.5 lack `oo::class` and both products report W002 on the definer. [Baseline positions and diagnostics](baseline.tsv)

The file-scope and ordinary-procedure controls offer the registry item. Both screenshots and both reporter examples still offer `scan` and `seconds`. The secondary `string` and `HTTP::` cases still offer `length` and `HTTP::header`. The inert and rebound cases preserve ordinary completion.

The four LSP regressions failed on the fresh baseline. The namespace procedure returned `(no args)`, and the switch arm, catch body and method returned no registry `length` item. The namespace-shadowing control passed.

```sh
cargo test --locked -p tcl-lsp-server --test e2e completion::completion_2733_
```

## Initial candidate

The fresh CLI and settled LSP diagnostics match the baseline for all 58 pairs. The namespace, catch and two switch examples now offer the registry `length` item on all five profiles. The namespace shadow and both reporter screenshot positions still return the expected items. Method completion is still missing on the three TclOO profiles. Removing the object call or switching to a named receiver also leaves it missing. [Fresh candidate comparisons](first-candidate.tsv)

Tcl 8.6.18, 9.0.5 and 9.1.0 also run three method controls. A [local procedure](repros/method-local-proc.tcl) selects `local`, a [receiver-local procedure](repros/method-receiver-shadow.tcl) selects `instance-local`, and the [replacement definer](repros/class-definer-rebound.tcl) prints `ignored` and leaves the braced body inert. The first candidate shows no registry `length` item for these controls. [Tcl results](method-control-tcl-reference.json)

## TclOO binding trace

The positioned substitution is present for `[string le abc]` in the written method body. The candidate's whole-module binding check filters both the class definer and the substitution head, even in a file containing just the class definition. The observed binding verdict accepts both names in the positive case and rejects `string` in the receiver-local shadow control.

The next candidate uses the observed binding verdict for the method sites alongside their written owner and lexical binding checks. The fresh build passed all 58 completion comparisons with unchanged CLI and settled LSP diagnostics. It also passed all 15 comparisons for the method-local, receiver-local and rebound-definer controls. The six focused language-server regressions passed on this candidate.

The [receiver eval control](repros/method-receiver-eval.tcl) defines its own `string` using the object's exported `eval` method. Tcl 8.6.18, 9.0.5 and 9.1.0 print `receiver-local` and exit 0. Tcl 8.4.20 and 8.5.19 reject the class definer. The second candidate still offers the built-in `length` for each TclOO profile in this control. [Fresh completion comparisons](second-candidate.tsv)

## Receiver-frame completion

The third candidate uses the compiler's existing receiver-frame analysis for retained TclOO method bodies. It offers `string length` in the reported method on Tcl 8.6–9.1 and preserves the receiver's own `string` when the object defines it through `eval`. The namespace, switch, catch and original iRules examples still return the expected items. Fresh CLI and settled LSP diagnostics are unchanged across the 58 original pairs and 20 TclOO binding controls. All six focused completion regressions passed on the third candidate. [Fresh candidate comparisons](third-candidate.tsv) [Receiver eval Tcl results](receiver-eval-tcl-reference.json)

The third candidate passed 10,714 compiler tests, 150 database tests, and 2,552 language-server tests. The first `rust-check` required Markdown backticks in a documentation comment. The final Rust check also required refreshing one line reference in the generated registry ledger. Both pre-PR gates passed, including 30 smoke tests. Fresh gate binaries repeated all 78 completion and diagnostic comparisons.

```sh
cargo test --locked -p tcl-compiler
cargo test --locked -p tcl-lsp-db
cargo test --locked -p tcl-lsp-server
make rust-check
make prep-pr NPROC=4
```

CI and Performance passed on `0c72ee694` with 32 successful checks and 16 skips. Review found no issues on that head. PR #2928 merged to rust at `d3f6e2d34`. The four completion contexts and original iRules examples passed on a clean merge build. The CLI identified itself as `tcl 0.1.0+gd3f6e2d3`. All 78 fresh completion and diagnostic comparisons, six LSP regressions and 110 Tcl reference executions passed after the merge. Issue #2733 is closed. [Review](https://github.com/bitwisecook/tcl-lsp/pull/2928#issuecomment-7667601979) [Merge](https://github.com/bitwisecook/tcl-lsp/commit/d3f6e2d34d3cf7c74ff6fb8dd15e606c4c9333a9) [PR](https://github.com/bitwisecook/tcl-lsp/pull/2928) [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49077817668) [Performance](https://github.com/bitwisecook/tcl-lsp/actions/runs/49077817669)

[Merged comparisons](merged.tsv) [Merged Tcl reference results](merged-tcl-reference.json) [Verification comment](https://github.com/bitwisecook/tcl-lsp/issues/2733#issuecomment-7669910853)

## C93 follow-up

The wider C93 finding still includes a procedure declared inside another procedure, `apply`, `uplevel`, and an array index in `expr`. The fresh PR binaries omit the registry `length` item in all four positions. The pinned Tcl scripts execute in every supported profile, with `apply` introduced in Tcl 8.5. These remaining C93 contexts are deferred pending capture of their written executable positions through the existing syntax walk. [Cases and results](c93-follow-up)

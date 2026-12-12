# C199 a rebound typed update can still be eliminated

The [group 8 witnesses](../../2408/group8) are `m1.tcl`, `m2.tcl`, `r3.tcl`, and `r7.tcl`. The reproduced area was the optimizer's shared dead-store and transitive-elimination proof. The issue worktree starts on `rust` at `029a79b06`. The baseline used fresh CLI and LSP binaries from a clean build in that worktree.

The original programs agree across Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5, and 9.1.0. `m1` prints `side`, `side`, and `done` on separate lines. `m2` prints `side`. `r3` prints `7`. `r7` exits 1 with no stdout and a wrong-arity error from `bump x` after the alias has rebound it. Run the four programs directly with each reference shell and capture stdout, stderr, and exit status before comparing the published rewrite.

The builtin dead-store control prints `done` on all five shells.

```tcl
proc go {} {set y 0; incr y; return}
go
puts done
```

The namespace-shadow variant prints `side` and `done` on all five shells.

```tcl
namespace eval ns {
    proc incr {args} {puts side; return 0}
    proc go {} {set y 0; incr y; return}
}
ns::go
puts done
```

## Product baseline and regression

The full optimiser deletes the typed call in all five profiles for `m1`, `m2`, `r3`, and the namespace-shadow control. The first `m1` output line is lost on Tcl 8.4.20 and both are lost on the later releases. `r7` keeps its original error on 8.4.20, and its rewrite prints `1` and exits 0 on the other four releases. The proven builtin dead-store control still prints `done` and its increment is removable. CLI and settled LSP agree after conversion from 1-based to 0-based coordinates. [Thirty baseline comparisons](baseline.tsv)

Before the fix, the new `opt_keeps_updates_with_rebound_command_heads` regression failed on the exact `m1` witness under Tcl 8.4.20. The original prints `side\nside\ndone\n`. The rewritten program prints `side\ndone\n`.

From the issue worktree, select each pinned Tcl release and an absolute fixture path from the linked group 8 witnesses. These are the commands used by the audit probes.

```sh
cargo build --locked -p tcl-cli -p tcl-lsp-server
probe=.claude/skills/tcl-probe/tcl_probe.py
bin="$CARGO_TARGET_DIR/debug"
python3 "$probe" diag "$repro" --tcl-bin "$bin/tcl" --dialect "tcl$release" \
  --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$repro" --server-bin "$bin/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
"$bin/tcl" opt --profile full --dialect "tcl$release" "$repro"
cargo test --locked -p tcl-cli --test value_transfers_cli_opt \
  opt_keeps_updates_with_rebound_command_heads -- --exact
```


## Candidate

CFG construction retains the source spans whose structured command binding is unproven, using the existing source-order command-binding resolver at dispatch. The elimination proof consults those spans, and cached CFG rebasing shifts them with their original source positions. This keeps the observable call wherever the source head can resolve to a different command.

The new regression passes. All 30 original and rewritten programs agree on stdout, stderr, result, completion and exit status. The source-bound builtin control still eliminates its dead increment. The candidate is commit `fe0e52f7e`, and the audit branch merged current rust `f593e57d4` before its full suites. [Candidate matrix](candidate.tsv)

The Tcl 8.4 profile still has a separate [W210 diagnostic gap](builtin-existence.md) on the rebound command.

## Suite scratch directory

The first integrated suite run saw the Cloud executor's synthetic `/tmp/.git`. Two report tests then treated their external fixture as part of the workspace. Both tests passed in a private directory under `/var/tmp` with no Git ancestor. The full rerun in that directory passed all 15 report tests and continued to the optimiser and compiler suites.

```sh
export TMPDIR="$(mktemp -d /var/tmp/tcl-lsp-audit.XXXXXXXX)"
cargo test --locked -p tcl-cli -p tcl-compiler
```

## Named binding check

The first integrated optimiser suite failed three existing controls. The initial check kept overwritten stores when a later source or unseen command made the command domain opaque. The refined check at `674d6ac39` uses named binding alternatives and the existing namespace-resolution facts. The store observers continue to account for the effects of unseen code.

All seven focused product tests passed, including the three failed controls and `opt_keeps_updates_with_rebound_command_heads`. A fresh CLI and LSP build reproduced all 30 candidate rows. A [forced namespace import](repros/namespace-import.tcl) also prints `side` then `done` before and after rewriting on each pinned shell. Its CLI W113 at 3:10 and settled LSP W113 at 2:9 agree. [Five additional comparisons](namespace-import.tsv)

```sh
cargo test --locked -p tcl-cli --test value_transfers_cli_opt -- \
  opt_keeps_a_store_ opt_still_rewrites_a_store_nothing_else_observes \
  opt_keeps_updates_with_rebound_command_heads
```

The full rerun at `674d6ac39` passed 455 CLI tests and 10,711 compiler tests. The compiler suite reported its six existing ignored tests. `make rust-check` and `make prep-pr NPROC=4` passed, including all 30 smoke tests. [PR #2924](https://github.com/bitwisecook/tcl-lsp/pull/2924) · [Clean review on that head](https://github.com/bitwisecook/tcl-lsp/pull/2924#issuecomment-7656622046)

## Merged verification

PR #2924 passed 32 CI checks and merged into `rust` at `88b8f77b0`. From that checkout, `cargo clean` followed by `cargo build --locked -p tcl-cli -p tcl-lsp-server` produced fresh binaries. The probe commands above gave the same 35 comparisons as the reviewed branch. All four exact reports and the three controls agreed on stdout, stderr, completion, result and exit status across the five Tcl profiles. Fresh CLI and settled LSP diagnostics still agreed on coordinates. The same focused test command passed all seven tests on merged `rust`. [Verification comment](https://github.com/bitwisecook/tcl-lsp/pull/2924#issuecomment-7657054134)

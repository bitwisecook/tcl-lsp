# C211 condition observes an unproven procedure completion

Fresh binaries on `rust` at `14bd3e929` preserve the procedure definition but replace `if {[catch {p maybe}]} {puts bad}` with `if {0} {}` (O101 and O107). The original prints `bad` and then `2`. The rewrite prints only `2`. This holds on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5, and 9.1.0. Both processes exit 0, have empty stderr, and complete with the empty result. CLI marks the condition constant at 2:4 (I230), and settled LSP marks it at 1:3. W302 warns about the missing catch result variable at CLI 2:6 and LSP 1:5.

Both valid Boolean arguments (`p 0` and `p 1`) make the procedure finish normally, and the folded `catch` condition is false as expected. A direct `error direct` folds to a true condition. An unproven procedure inside a command word of the protected body (`set value [p maybe]`) keeps the original `catch` and prints `bad` before `2`. [25 baseline comparisons](baseline.tsv)

The [exact fixture](repros/exact.tcl) comes from [the group 8 hunt](../../2134/group8/hunt/t26_if_cond.tcl).

Run in the issue worktree with the five reference Tcl shells on `PATH`. Set `repro` to an absolute fixture path under `repros`. Repeat for `release` values `8.4`, `8.5`, `8.6`, `9.0`, and `9.1`.

```sh
cargo build --locked -p tcl-cli -p tcl-lsp-server
probe=.claude/skills/tcl-probe/tcl_probe.py
bin="$CARGO_TARGET_DIR/debug"
python3 "$probe" diag "$repro" --tcl-bin "$bin/tcl" --dialect "tcl$release" \
  --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$repro" --server-bin "$bin/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
"$bin/tcl" opt --profile full --dialect "tcl$release" "$repro"
```

The runtime comparison writes the source and the rewrite in turn to the same temporary file. It runs each script directly and then sources it under `catch` to capture the completion code and Tcl result.

The new `opt_keeps_a_catch_whose_callee_may_raise` regression failed first on Tcl 8.4.20. The original exited 0 and printed `bad\n2\n`. The rewritten script also exited 0 and printed only `2\n`.

## Candidate

A protected script runs its commands under a policy that requires a proved procedure completion. The procedure re-run can have reachable normal exits while still leaving another completion unproven. The shared value-transfer driver now declines a protected result in that case. Built-in routes still evaluate their words with the existing ordered local-write policy.

The regression passes, with the exact and nested-word conditions retained and the valid-argument and direct-error conditions still folded. The false I230 disappears in both CLI and settled LSP for the exact program. W302 remains on every case. All 25 runtime comparisons agree on stdout, stderr, exit, completion, and result. [Candidate validation](candidate.tsv)

After merging current rust `029a79b06` into the issue branch, the full CLI suite passed (454 tests) and the compiler suite passed (10,711 tests). The fresh product comparisons on the integrated branch matched the 25 candidate rows, including each diagnostic coordinate.

The change is commit `b8962516f`. Both repository gates passed at `f4e830d80`, including 30 smoke tests. [PR #2923](https://github.com/bitwisecook/tcl-lsp/pull/2923) passed all 32 applicable checks and received a [clean review on that head](https://github.com/bitwisecook/tcl-lsp/pull/2923#issuecomment-7654121059).

## Merged verification

The PR merged into rust at `f593e57d497654a4ae39ae020bb8b11ad76ddbd5`. With no builds running, `cargo clean` cleared the shared audit target before the CLI and LSP build above. The fresh product re-check matched all 25 [candidate rows](candidate.tsv), including the retained W302 and diagnostic coordinates. The exact program prints `bad` then `2` on every pinned Tcl release. The same regression passes on merged rust. [Verification comment](https://github.com/bitwisecook/tcl-lsp/pull/2923#issuecomment-7654730927)

```sh
cargo test --locked -p tcl-cli --test value_transfers_cli_opt \
  opt_keeps_a_catch_whose_callee_may_raise -- --exact
```

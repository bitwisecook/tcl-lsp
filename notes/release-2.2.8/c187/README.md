# C187 expression math function can write its caller's frame

The [exact group 8 witness](../../2408/group8/repro/mf2408.tcl) calls `poke(1)` in an expression in `f`. `::tcl::mathfunc::poke` sets `y` in `f` through `uplevel 1`. Tcl 8.5.19, 8.6.18, 9.0.5 and 9.1.0 all print `99` and exit 0. Tcl 8.4.20 stops at the procedure definition with `unknown namespace`.

On the four releases that provide the math-function namespace, the [local-result control](repros/mathfunc-local-result.tcl) and [short-circuit control](repros/mathfunc-short-circuit.tcl) both print `1` and exit 0. On 8.4.20 they fail at the same definition. The [builtin control](repros/mathfunc-no-rebind.tcl) prints `1 1` on all five releases. The [archived secondary witness](../../2408/group8/repro/mf2408b.tcl) defines a replacement for `abs` but never calls it. It has empty stdout and exits 0 on 8.5–9.1, and exits 1 at its definition on 8.4.

Fresh CLI and LSP on `rust` `f593e57d4` reproduce four runtime differences. On Tcl 8.5–9.1 the exact program prints `99`, and the O100 rewrite prints `1`. Both forms have empty stderr, exit 0 and complete with an empty Tcl result. On 8.4 both forms fail at the procedure definition with the same error. All controls match their rewrites. CLI and settled LSP report the unused `z` assignment at 2:25 and 1:24 respectively for the exact witness. [25 baseline comparisons](baseline.tsv)

The compiler regression `optimisation_keeps_caller_writes_from_math_functions` failed first on Tcl 8.5.19. Its rewrite kept the math call and forwarded the stale `return 1`. The CFG for `f` carries `y#1 = const(1)` straight through `poke(1)` because it records no caller-frame write for the call.

```sh
cargo build --locked -p tcl-cli -p tcl-lsp-server
probe=.claude/skills/tcl-probe/tcl_probe.py
bin="$CARGO_TARGET_DIR/debug"
python3 "$probe" diag "$repro" --tcl-bin "$bin/tcl" --dialect "tcl$release" \
  --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$repro" --server-bin "$bin/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
"$bin/tcl" opt --profile full --dialect "tcl$release" "$repro"
"tclsh$release" "$repro"
```

Set `repro` to an absolute path to the witness or a control. Repeat for `release` values `8.4`, `8.5`, `8.6`, `9.0` and `9.1`.

## Candidate

The existing expression walk now records reachable math function invocations in evaluation order. The substitution effect walk resolves their heads through the same bindings as other invocations. The registry determines whether the release uses a command table for math functions. This lets `poke(1)` contribute its caller-frame effects while preserving the short-circuit and Tcl 8.4 controls.

The initial candidate passed the regression and all 35 runtime comparisons. That includes the exact and original control fixtures, a [namespace-local custom function](repros/namespace-poke.tcl) and a [namespace-local replacement for `abs`](repros/namespace-abs.tcl). CLI and settled LSP agree for every case. The exact side-effecting program on Tcl 8.5–9.1 has no W211 under the existing caller-frame observability policy. The diagnostics of its original controls match the baseline. [Candidate comparisons](candidate.tsv)

The worktree fix is `bfdf1ec17`. Its ordinary merge of current rust `88b8f77b0` is `8c6df01d5`.

## Native dispatch control

The first full compiler run failed `renaming_a_math_function_stops_the_native_arm`. After `rename ::tcl::mathfunc::abs {}`, the implicit math call can reach `unknown`. Recording the resulting command-table uncertainty made the native tier fall back on the entire `[expr {abs($a)}]` command. The existing control requires the runtime math-function dispatch within the native expression.

On Tcl 8.5–9.1, a replacement `unknown` receives `tcl::mathfunc::noSuch 6` when `expr {noSuch(6)}` runs. Tcl 8.4 reports `unknown math function`. The follow-up retains that effect and uses the existing dispatch contents analysis to prove the standalone `expr` word's entry when named rebindings concern only math functions. An earlier math call in a condition widens the proof before later words. The [condition-rebind witness](repros/condition-rebind.tcl) prints `expr-rebound` on Tcl 8.5–9.1 and fails at the math function definition on Tcl 8.4.

Both native controls passed at `82bf4ca2c`, including the original test unchanged. The full `cargo test --locked -p tcl-compiler` run passed 10,713 tests with six existing ignored tests. A fresh product build is checking the original cases and controls.

```sh
cargo test --locked -p tcl-compiler --lib -- \
  renaming_a_math_function_stops_the_native_arm \
  a_prior_math_dispatch_in_a_condition_prevents_an_expression_entry_proof
```

## Fresh integrated probes

The CLI identified the fresh build as `82bf4ca2c`. Fresh CLI and settled LSP probes matched all 35 rows from the first candidate. The additional condition control matched on all five references, with full stdout, stderr, exit status and Tcl completion and result unchanged. The CLI W113 on the replacement at 3:10 maps to settled LSP 2:9. [Condition comparison](condition-rebind.tsv)

The external expression witnesses for #2498, #2500, #2502, #2503 and #2504 also retained their prior diagnostic verdicts in both products on Tcl 8.6 and 9.0 profiles. The CLI enabled S100–S102 when checking the shimmer cases. These are candidate controls. The full external re-check uses the fresh RC build.

## Review head

Clippy identified a missing statement terminator in the Rust surface walk. The formatting fix at `b1a8f2ad1` was rebuilt, and fresh CLI, settled LSP and runtime probes repeated all 40 comparisons. The full compiler suite ran at `82bf4ca2c` before this formatting change. `make rust-check` and `make prep-pr NPROC=4` passed at `b1a8f2ad1`, including all 30 smoke tests. [PR #2925](https://github.com/bitwisecook/tcl-lsp/pull/2925)

PR #2925 merged at `2a6f742b1` after 32 successful checks. The completed review on `b1a8f2ad1` had no findings, and there were no inline review threads. The clean merged build has the same source tree as the reviewed head. [Review](https://github.com/bitwisecook/tcl-lsp/pull/2925#issuecomment-7657770923)

## Merged verification

After advancing the checkout to `rust` `2a6f742b1`, `cargo clean` and `cargo build --locked -p tcl-cli -p tcl-lsp-server` produced fresh binaries. The 35 original candidate rows and the five condition rows matched the reviewed results exactly. Across Tcl 8.4–9.1 the original and rewritten scripts agreed on stdout, stderr, exit status, Tcl completion code and Tcl result. CLI and settled LSP diagnostics agreed after coordinate conversion. The compiler regression and both native controls passed on this checkout. [Verification comment](https://github.com/bitwisecook/tcl-lsp/pull/2925#issuecomment-7658578380)

```sh
cargo test --locked -p tcl-compiler --test value_transfer_witnesses \
  optimisation_keeps_caller_writes_from_math_functions -- --exact
cargo test --locked -p tcl-compiler --lib -- \
  renaming_a_math_function_stops_the_native_arm \
  a_prior_math_dispatch_in_a_condition_prevents_an_expression_entry_proof
```

# C188 caller writes through an autoload handler

The [exact report](../../2408/group8/repro/unk2408.tcl) redefines `unknown`, then calls `parray` inside `p` before returning `x`. In a fresh Tcl interpreter `parray` is autoloaded. The replacement handler receives the call, writes `x` in `p` through `uplevel 1` and returns. The original prints `99` on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The O100 rewrite on a clean build of `rust` `88b8f77b0` prints `1` on every release. Both forms exit 0 with no stderr and an empty final Tcl result. CLI and settled LSP emit no diagnostics for the exact case.

The [second lazy command](repros/second-lazy-command.tcl), `auto_reset`, also prints `99` originally and `1` after the current rewrite on all five references. All five other controls matched their original scripts in the fresh build. The [original handler](repros/parray-default-handler.tcl) and [preloaded library](repros/parray-already-loaded.tcl) print `a(k) = v` and `1`. The [initially present helper](repros/bootstrapped-helper.tcl) prints `1`. The [local binding](repros/local-binding.tcl) prints `local` and `1`. The [alias handler](repros/alias-handler.tcl) prints `99`. [35 comparisons](baseline.tsv)

The [library index probe](repros/library-index.tcl) distinguishes commands present at interpreter start from unloaded `tclIndex` entries. `parray` and `auto_reset` have index entries on every pinned Tcl release. `unknown` and `auto_qualify` are initially present on all five. The Tcl 9 `foreachLine`, `readFile` and `writeFile` rows also have index entries on both Tcl 9 releases.

Run in the issue worktree with `repro` set to the exact report or a control's absolute path and `release` set to each of `8.4`, `8.5`, `8.6`, `9.0` and `9.1`.

```sh
cargo clean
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

The comparison runs the original and transformed text at the same temporary file path and records stdout, stderr, exit status, `catch` completion code and result. The test-first regression `optimisation_keeps_caller_writes_from_a_rebound_autoload_handler` failed on the baseline with `1` instead of `99` on Tcl 8.4.20.

## Candidate

The registry's `AutoloadedLibraryProc` trait identifies library commands that can reach the interpreter's fallback before loading. The existing command-binding resolver adds a replacement handler as a possible target alongside the library implementation. Explicit local bindings and the original handler retain their precedence and ordinary effects.

The regression passed at `5c0164f64`, including the second lazy command, preloaded library and default-handler controls. The default-handler case still folds `return $x` to `return 1`. A fresh product build then matched all 35 original and transformed comparisons on the five reference releases. CLI and settled LSP diagnostics agreed after coordinate conversion. [Candidate comparisons](candidate.tsv)

The local `parray` control still reports W210 on `a` in both builds even though the namespaced `proc parray` never reads the variable. The other diagnostic in this control is W214 for the unused `name` parameter. C222 tracks the W210 observation separately.

```sh
cargo test --locked -p tcl-compiler --test value_transfer_witnesses \
  optimisation_keeps_caller_writes_from_a_rebound_autoload_handler -- --exact
```

## Integrated validation

The C188 branch includes merged C187 from `2a6f742b1`. The merge retained both independent regression tests. `make codegen` completed with no generated-file changes, and `cargo xtask registry-axes --check` passed. The full compiler suite passed 10,714 tests with six existing ignored tests. The registry passed all 1,487 tests. A fresh CLI and LSP build of `ae733ae87` repeated all 35 matching comparisons. Both `make rust-check` and `make prep-pr NPROC=4` passed on that head, including all 30 smoke tests. [PR #2926](https://github.com/bitwisecook/tcl-lsp/pull/2926)

```sh
cargo test --locked -p tcl-registry -p tcl-compiler
cargo build --locked -p tcl-cli -p tcl-lsp-server
```

## Review follow-up

The review on `ae733ae87` requested a regression through the product. The new CLI test runs `tcl opt` on the exact script, the preloaded library and the default handler. It compares original and transformed output across Tcl 8.4–9.1. The test passed after a clean build. [Review](https://github.com/bitwisecook/tcl-lsp/pull/2926#issuecomment-7659076806)

The first CI run failed in four Spec Studio checks. The new registry example listed its source annotations out of execution order and left the owning `parray` call unlabelled. The generated registry reference also lacked the new trait. The follow-up fixes the example and regenerates the reference. All 344 Spec Studio tests pass locally, including the four failures from CI. [CI shard](https://github.com/bitwisecook/tcl-lsp/actions/runs/49021166951/job/150782969209)

```sh
cargo test --locked -p tcl-cli --test value_transfers_cli_opt \
  opt_keeps_caller_writes_from_a_rebound_autoload_handler -- --exact
UPDATE_REFERENCE=1 cargo test --locked -p tcl-spec-studio --test reference_doc
cargo test --locked -p tcl-spec-studio
```

At `c4e9cd0e8`, all 456 CLI, 10,714 compiler and 1,487 registry tests passed, with six existing compiler tests ignored. A fresh product build repeated the same 35 matching comparisons. `make rust-check` and `make prep-pr NPROC=4` passed, including all 30 smoke tests. That head is published on #2926. [Re-review request](https://github.com/bitwisecook/tcl-lsp/pull/2926#issuecomment-7660762260)

PR #2926 merged at `b58cd0e25` after all 32 applicable CI checks passed and the re-review of `c4e9cd0e8` completed with no findings. [CI run](https://github.com/bitwisecook/tcl-lsp/actions/runs/49031820117) [Re-review](https://github.com/bitwisecook/tcl-lsp/pull/2926#issuecomment-7659076806)

Verified complete on a clean build of merged `rust` at `b58cd0e25`. The exact report and six controls repeated the 35 candidate comparisons across Tcl 8.4–9.1. Original and transformed stdout, stderr, Tcl result and exit status matched. Fresh CLI and settled LSP diagnostics matched after coordinate conversion. Both the compiler and CLI regression tests passed on the merge commit. [Verification comment](https://github.com/bitwisecook/tcl-lsp/pull/2926#issuecomment-7661149128)

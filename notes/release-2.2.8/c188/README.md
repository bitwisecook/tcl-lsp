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

The comparison runs the original and transformed text at the same temporary file path and records stdout, stderr, exit status, `catch` completion code and result. The test-first regression `optimisation_keeps_caller_writes_from_a_rebound_autoload_handler` is running against the baseline.

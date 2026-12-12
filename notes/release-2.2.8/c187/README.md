# C187 expression math function can write its caller's frame

The [exact group 8 witness](../../2408/group8/repro/mf2408.tcl) calls `poke(1)` in an expression in `f`. `::tcl::mathfunc::poke` sets `y` in `f` through `uplevel 1`. Tcl 8.5.19, 8.6.18, 9.0.5 and 9.1.0 all print `99` and exit 0. Tcl 8.4.20 stops at the procedure definition with `unknown namespace`.

On the four releases that provide the math-function namespace, the [local-result control](repros/mathfunc-local-result.tcl) and [short-circuit control](repros/mathfunc-short-circuit.tcl) both print `1` and exit 0. On 8.4.20 they fail at the same definition. The [builtin control](repros/mathfunc-no-rebind.tcl) prints `1 1` on all five releases. The [archived secondary witness](../../2408/group8/repro/mf2408b.tcl) defines a replacement for `abs` but never calls it. It has empty stdout and exits 0 on 8.5–9.1, and exits 1 at its definition on 8.4.

The audit worktree begins at `rust` `f593e57d4`. This is reference-shell evidence. Fresh product comparisons are pending.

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

# C212 `string is double` on Tcl 8.4

The [exact report](exact-double.tcl) prints `1` for `09` and `0x1p3` on Tcl 8.4.20. Tcl 8.5.19 and 8.6.18 print `0` for both. Tcl 9.0.5 and 9.1.0 accept `09` and reject `0x1p3`. The original [sii4 vector](sii4.tcl) also covers neighbouring integer and strict classification cases.

The [double controls](double-controls.tcl) show the 8.4 read position for `09junk` at 2 and for `0x1p3junk` at 5. Tcl 8.5 and 8.6 stop at 1 and 3 respectively. A plain `012`, `012.0`, `0x1f` and `.5` pass across all five releases. The [range controls](double-bounds.tcl) cover hexadecimal overflow, underflow and the unsigned integer boundary. On 8.4, `0x1p-1074` is a double, `0x1p-1075` fails at −1, and the largest finite double is accepted up to the rounding boundary. An integer above `UINT64_MAX` fails at −1, while adding trailing whitespace lets the same digits pass via the floating-point read.

The [suffix controls](double-tail.tcl) also distinguish the two readers. Tcl 8.4 accepts `NaN()`, `NaN(foo)` and `NaN(_1)` through the C library. Every later pinned release leaves the unrecognised suffix at index 3. Tcl 8.4 accepts a trailing nonbreaking space or em space after `1`; every later release reports index 1. All five reject those characters at the start and accept vertical tab on either side. [25 native Tcl runs](tcl-results.json)

The 8.4 implementation first attempts an unsigned integer read if `TclLooksLikeInt` accepts the shape. A full read returns immediately, including its range result. The remaining forms use C `strtod`, which accepts the leading-zero decimal and hexadecimal floating-point cases. Tcl 8.5 and later read through `TclParseNumber`. The existing numeric owner distinguishes runtime, expression and command reads. The current `string is double` runtime route asks the shared `number::parse` reader for a prefix. [Tcl 8.4 implementation](https://github.com/tcltk/tcl/blob/core-8-4-20/generic/tclCmdMZ.c)

The audit worktree starts from `rust` `d3f6e2d34`. Fresh TclVM, standalone runtime, CLI and settled LSP baselines are pending.

```sh
cargo build --locked -p tcl-cli -p tcl-lsp-server -p tcl-vm-cli
cargo build --locked --manifest-path runtime/rust/Cargo.toml --example run_script
"$reference_tclsh" "$fixture"
"$products/tclvm" --tcl-version "$release" "$fixture"
"$products/examples/run_script" --quiet --tcl-version "$release" "$fixture"
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$fixture" --tcl-bin "$products/tcl" \
  --dialect "tcl$release" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$fixture" --server-bin "$products/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
```

# C212 `string is double` on Tcl 8.4

The [exact report](exact-double.tcl) prints `1` for `09` and `0x1p3` on Tcl 8.4.20. Tcl 8.5.19 and 8.6.18 print `0` for both. Tcl 9.0.5 and 9.1.0 accept `09` and reject `0x1p3`. The original [sii4 vector](sii4.tcl) also covers neighbouring integer and strict classification cases.

The [double controls](double-controls.tcl) show the 8.4 read position for `09junk` at 2 and for `0x1p3junk` at 5. Tcl 8.5 and 8.6 stop at 1 and 3 respectively. A plain `012`, `012.0`, `0x1f` and `.5` pass across all five releases. The [range controls](double-bounds.tcl) cover hexadecimal overflow, underflow and the unsigned integer boundary. On 8.4, `0x1p-1074` is a double, `0x1p-1075` fails at −1, and the largest finite double is accepted up to the rounding boundary. An integer above `UINT64_MAX` fails at −1, while adding trailing whitespace lets the same digits pass via the floating-point read.

The [suffix controls](double-tail.tcl) also distinguish the two readers. Tcl 8.4 accepts `NaN()`, `NaN(foo)` and `NaN(_1)` through the C library. Every later pinned release leaves the unrecognised suffix at index 3. Tcl 8.4 accepts a trailing nonbreaking space or em space after `1`; every later release reports index 1. All five reject those characters at the start and accept vertical tab on either side. [25 native Tcl runs](tcl-results.json)

The 8.4 implementation first attempts an unsigned integer read if `TclLooksLikeInt` accepts the shape. A full read returns immediately, including its range result. The remaining forms use C `strtod`, which accepts the leading-zero decimal and hexadecimal floating-point cases. Tcl 8.5 and later read through `TclParseNumber`. The existing numeric owner distinguishes runtime, expression and command reads. The current `string is double` runtime route asks the shared `number::parse` reader for a prefix. [Tcl 8.4 implementation](https://github.com/tcltk/tcl/blob/core-8-4-20/generic/tclCmdMZ.c)

Both fresh engines on `rust` `d3f6e2d34` print `09 0` and `0x1p3 0` in the exact Tcl 8.4 comparison. Each engine matches 20 of 25 executions. All five divergences are on Tcl 8.4, including the original vector, the exact report, and the prefix, range and suffix controls. Fresh CLI and settled LSP agree on all 25 diagnostic comparisons for the emitted codes. The runtime difference is visible in the command result and `-failindex`. [Fresh results](fresh-products.json) [Binary hashes](binaries.sha256)

Defer to the S1 numeric read. Tcl 8.4 needs a shared read for both its wide-integer pass and the C floating-point prefix, with the original range and character offsets for both runtimes. The existing prefix parser currently supplies expression-style rules. The [C228 optimiser follow-up](../../c228/README.md) records a separate release-dependent fold in the same command.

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

Verified complete on a fresh `rust` build at `f95c03d899c0422caf9a1f0f64c6c67dec507401` after [PR #3037](https://github.com/bitwisecook/tcl-lsp/pull/3037). Both engines classify `09` and `0x1p3` as doubles on Tcl 8.4, with the prefix, range and suffix controls matching the pins. [Verification](https://github.com/bitwisecook/tcl-lsp/issues/2933#issuecomment-7740833095)

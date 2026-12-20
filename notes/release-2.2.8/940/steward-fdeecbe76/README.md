# #940 steward replay on `fdeecbe76`

On 20 December 2026, a clean detached checkout of `fdeecbe76` built debug `tcl` and `tcl-lsp-server` in an isolated Cargo target using `cargo build --locked -p tcl-cli -p tcl-lsp-server`. Both probe surfaces reported fresh binaries. The CLI included suppressed diagnostics. LSP diagnostics settled with each fixture in a separate workspace.

- The original braced-list iteration, the explicit `list` control and the reporter’s conditional accumulator were clear on every tested surface and profile. The declared-procedure accumulator control was also clear.
- All 91 product comparisons matched the [merged shimmer expectations](../merged-1d668a11/README.md), with no suppressed S100, S101 or S102. This covers 13 fixtures on five CLI profiles and two LSP profiles. The deliberate conversion and oscillation controls kept their exact codes and positions. [Product results](product.tsv)
- All 65 direct executions exited zero with empty stderr on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The original braced-list iteration and the explicit-list control produced identical stdout on each interpreter. [Native results](native.json)

Binary SHA-256 digests:

```text
d0f200c44ae22a0b90cfc6fb30601b310bbefe1a6ae12dcd65c64e3e57efa019  tcl
c37059ee72a49c709a8a72d245d2fa5472040a5c887370d9485c18636bd5a513  tcl-lsp-server
```

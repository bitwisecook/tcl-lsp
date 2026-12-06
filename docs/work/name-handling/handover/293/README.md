# Item 293 — MCP dependencies

The CLI and MCP both query the KCS index through `tcl-kcs-help` and select
legacy conversion hints through `tcl-ide-diagnostics`. BIG-IP object and
capture reports use `f5-explain`. Its callers supply the selected iRules
facts, installed event order, passphrase policy and optional live simulator.
MCP refuses an encrypted UCS that has no passphrase, including when a
controlling terminal exists. The CLI keeps its existing prompt policy.

The two CLI edges are absent from MCP's locked normal tree, along with
`clap`, `russh` and `tcl-explorer`. The normal `f5-explain` tree excludes
`tcl-irule-test`, `tcl-vm` and `tcl-catalogue`. The existing `f5-xc` tree
excludes `tcl-lsp-core`. Deduplicated normal/build packages in the MCP cone
fell from 621 to 548, counting external and workspace packages by Cargo
package identity. The session-free analysis migration stays with item 484.
The crate-layer refresh also drops five expired VM test-support exceptions
from item 291's manifest changes.

## Verification

- MCP reproduced the same 156 passes and two failing test names as the
  pre-extraction tree. The failures are the existing
  `analyze_seeds_the_default_off_codes_and_enable_reaches_them` and
  `every_row_renders_through_analyze` policy tests.
- Five CLI JSON fixtures and four MCP response payloads matched the
  pre-extraction binaries byte for byte. The fixtures cover help, legacy
  diagnostics, static explanations, and simulated explanations. The built
  SQLite index was also byte-identical.
- The focused Tcl CLI legacy test passed. The two simulator integration
  tests reproduce item 650’s pre-extraction native string-protocol refusal. All three object
  explain fixtures reproduce the prior CLI bytes and differ from the
  older goldens. The three other capture integration tests passed.
- The original-source inventory test now checks the public object report
  for unavailable, empty and sorted event declarations. Two owner-local
  flow invariant tests still check explicit route-domain addresses and the
  exact TLS/request ordering controls. The capture fixtures cannot supply
  route-domain suffixes or all original connection flags. No test-only
  visibility was added.
- An MCP stdio request for an encrypted fixture with no passphrase and an
  attached controlling terminal returned the passphrase error. The test
  tool call did not write to the terminal or wait for input.
- Strict library/binary Clippy passed for the changed production crates.
  The crate-layer, module-layer, grammar-bypass, owner-resolution,
  registry-axes, catalogue-caller, host lockfile and nextest metadata checks
  passed. Formatting, Rust test path ownership and licence headers also passed. The full Now 5 gate pass remains stage-end work.

With the MCP test-profile build warm, edits to `rust/tcl-cli/src/main.rs`
and `rust/f5-cli/src/main.rs` rebuilt zero units in 0.37 s. The unchanged
control also rebuilt zero units. Cold startup through `scripts/tcl-mcp`
was not measured.

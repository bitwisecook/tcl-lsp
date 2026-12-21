# 2.2.8 release candidate verification

The [final RC replay](final-033572f50/README.md) is on clean `033572f50`. It includes 506 product checks, 417 current pinned Tcl and Jim comparisons, and a live 29-report GitHub inventory check. The earlier RC receipt below is retained for provenance.

The local `2.2.8-rc.1+gc66259ff` binaries were built from a clean checkout of `rust` at `c66259ff83c20e061ed03fa7797dcee951aebfdd`. The merged #2438 source tree is identical to the reviewed tree. Its own replay passed 60 fresh CLI and settled LSP comparisons and 300 original-versus-rewritten comparisons on every pinned Tcl interpreter. [Binary hashes](binaries.sha256) [#2438 merged verification](../2438/README.md#merged-rust-verification)

The RC covered all 28 external reports fixed since v2.2.5. It matched 405 product checks and 368 Tcl and Jim runs. Product checks include 245 diagnostic comparisons, 52 editor checks, seven pack lifecycle comparisons, 78 completion checks and 23 case-file checks. The remaining ten diagnostic comparisons reproduce the two #2117 early-read gaps across Tcl 8.4–9.1. Both original #2117 spellings stay clear. [Totals](summary.json) [Diagnostic results](diagnostics.json) [Editor results](editor.json) [Pack lifecycle](2181.json) [Completion](2733.json) [Case-file results](2288.json) [Tcl and Jim results](tcl-jim.json) [#2117 controls](../tcltest-baseline/README.md)

The first #2555 replay expected the later-profile result on Tcl 8.4. The merged #2812 regressions explicitly retain both diagnostics on the 8.4 profile. A separate comparison of the prior fresh `rust` build and an RC rerun matched all ten checks across the five profiles, including CLI 8:1 and 8:18 and settled LSP 7:0 and 7:17 on 8.4. All ten native file-output controls also passed. The first-pass receipt and the confirmed receipt are both recorded. [Profile comparison](2555-profile-confirmation.json) [Merged regression](https://github.com/bitwisecook/tcl-lsp/blob/c66259ff83c20e061ed03fa7797dcee951aebfdd/rust/tcl-compiler/src/analyser/diagnostics/release_diagnostic_reports.rs#L98) [Build and replay receipts](build-and-replay.json)

The final GitHub sweep on 14 December 2026 UTC found no issues opened since 12 December 2026. All 28 external reports in the inventory remain closed and have a verification comment for this build. [Verification comments](issue-comments.json) [External witnesses and controls](../rc-external-inventory.md)

Use the report inventory for fixtures and rerun each profile with the pinned Tcl or Jim interpreter. The product checks use the fresh-binary option and wait for settled LSP results.

```sh
cargo clean
GIT_HASH=$(git rev-parse --short=8 HEAD) TCL_LSP_VERSION=2.2.8-rc.1 \
  cargo build --locked --release -p tcl-cli -p tcl-lsp-server
products="$CARGO_TARGET_DIR/release"
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$fixture" --tcl-bin "$products/tcl" \
  --dialect "$profile" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$fixture" --server-bin "$products/tcl-lsp-server" \
  --language-id "$profile" --settle --require-fresh --json
```

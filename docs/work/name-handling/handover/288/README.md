# 288 · SpecTcl source-store boundary

## Survey

The loader uses LSP core for the source-store types and the source geometry
of pack notices. The other references in the loader are test-only. The
source decoder also serves the CLI and server. Its style diagnostic
renderer uses LSP ranges and belongs with the style diagnostics.

Item 251 has landed. The pack-source grammar lives under
`tcl_source::spectcl`. Item 270 has already removed LSP core's reverse dev
dependency on SpecTcl. The formatter/loader contract needs a test host that
can name both crates. The formatter/loader test and the notice-to-action
round trip already live in `tcl-spectcl-it`. The cold/warm notice geometry
check already lives separately in the loader.

## Work packages

1. Move `ScriptEncoding` to `tcl_cmd_core::encoding` and rewrite its
   callers. Extract the store, URI projection and decoder as
   `tcl-source-store`. Keep the W107/W109 renderer with source style.
2. Move the pack notice geometry and constructors to the SpecTcl source
   grammar. Keep notice payloads and quick fixes in LSP core.
3. Keep cache geometry and quick-fix coverage at their existing boundaries.
   Move the formatter/loader test from `tcl-spectcl-it` when item 315
   establishes its LSP integration host. Preserve the store and browser byte-loading contracts. Remove the
   loader's LSP core dependency and rewrite the remaining consumers.
4. Apply the item 280 crate-move checklist to the ownership ledgers,
   scanner roots, retired APIs, test custody, contracts and lockfiles.
   Generate the deny rules together with item 314.
5. Check both crates' dependency trees, compare the LSP core, database and
   server integration failure sets by name, and compare workspace clippy and
   xtask gates with the base. Exercise the SpecTcl and browser host tests.

## Verification

Pending at base `2e1941cd5480`. This handover precedes the code move.

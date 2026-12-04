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

## State on 3 December 2026

The source-store code and pack notice subjects have moved in the shallow
`work` checkout. `rg tcl_lsp_core rust/tcl-spectcl` returns no match.
The normal loader and browser-explorer trees omit LSP core. The root and
eight affected host lockfiles have been regenerated. The formatter and
quick-fix contract tests already lived in `tcl-spectcl-it` at the base.
Item 315 covers the later integration-test partition.

The initial base suite build began at `2e1941cd54804`. Full integration
comparisons, xtask gates, clippy, and browser validation remain pending.

Workspace clippy with `--all-targets -- -D warnings`, formatting and the
host lockfile check passed. The first conformance run reached the harness
before Tcl and Jim provisioning completed. Its 808 setup failures are
excluded from the comparison. The comparison will use the complete Tcl
and Jim matrix plus the per-revision VM and runtime binaries.

The focused source boundary run passed 128 `tcl-source` unit tests,
24 source conformance tests, 42 `tcl-source-store` unit tests and its
decoder doctest. Both pre-existing opt-in source tests also passed when
run explicitly. The moved saved-source
lease test uses a concurrent public store write.

The source store is registered with the workspace test shards, native LSP
archive, SpecTcl compatibility runner and browser workflows. The CI path
checks report the same catalogue, model and values path drift as
`2e1941cd5480`. The SpecTcl path contract and workflow mirror checks pass.

## Verification on 4 December 2026

Workspace Clippy and all 50 xtask gates passed at `fe5044471947`.
The three integration suites were compared by failing test name against
`2e1941cd5480`. The four core, one database and two server failures
seen only at the verification revision have follow-ups 566–569 in the
[plan](../../plan.md).

The browser release check stops in compiler import configuration. Item
570 owns that blocker and 288 remains open for browser verification.
Item 571 records the shipped string corpus assertion from the
additional SpecTcl check.

## Browser build follow-up on 4 December 2026

The first WASM release attempt failed in the compiler before it reached
the browser test. Item 570 now has a path-only change that resolves the
IR types directly and qualifies the trace type at its existing debug
references. The browser release build and supplied-byte pack test still
need to run against that change.

At `144cd7f46`, the actual browser release built successfully. Its Node
protocol test loaded a host-supplied `.tclspec` as part of the bundled
tier, ran a supplied hook on a cold and changed document, and loaded all
eight shipped packs exactly once without a notice. The full host suite
reported the navigation failures tracked in items 586 and 587. The
VS Code web extension run is separate.

The VS Code Chromium test passed eleven checks, including extension
activation, direct and editor-routed tokens, diagnostics and restart.
The two unopened-sibling navigation checks timed out and are recorded
in item 588. The source boundary and the browser's supplied pack-byte
contract are complete.

# 289 · IDE feature crates

## Survey

At `e3bdc0ba`, item 277 is marked completed. `Finding` wraps the
`tcl-model` diagnostic and carries LSP report data separately.
`tcl-model` owns `Producer`. Compiler producers still own their typed
evidence. The move uses that boundary and rewrites paths only in the
compiler crates being split concurrently.

The source store and SpecTcl notice geometry now have separate owners.
The domain dependencies still in core are BIG-IP and APL document
parsing and tokens, iRules operand tokens and ILX navigation, BIG-IP
config findings and partition actions, and ssl::tcl findings. The
database uses the generic token, symbol, workspace and diagnostic
shapes. CLI support, Spec Studio and F5 tools use smaller slices, and
the server and MCP use multiple feature groups. Only entry points
should register the adapters. The move uses the current registry and
analysis inputs while the future facts and intervals land separately.

## Work packages

1. Seed the module-rank inventory and check current edges against the
   design. Split position helpers, resolution and navigation, and move
   shared source-documentation, workspace index shapes, frame walking
   and edit types to the lowest owning group. Resolve equal-rank
   dependencies before creating the crates.
2. Move domain parsing, tokens, finding conversions, navigation and
   actions behind feature contribution APIs. Register the F5 and
   ssl::tcl adapters in the existing entry points and preserve their
   applicable profile and document selection.
3. Put dialect profile selection in `tcl-catalogue`. Pass existing
   analysis, context and registry inputs into the features. Audit
   caller-supplied analysis for equivalent settings, and preserve
   standalone operations whose callers must obtain analysis first.
4. Extract model and names, then diagnostics and workspace, symbols and
   format, navigation, assist, tokens and views, and finally edit.
   Rewrite consumers of each feature to its public API and retire
   `tcl-lsp-core`. Repartition the tests and move the fixtures with
   items 315 and 316. Keep test-required behavior at public seams.
5. Update the layer and exception ledgers, ownership and API scanner
   roots, test custody and host lockfiles using item 280's checklist.
   Generate the deny block with `cargo xtask crate-layer --write`.
6. Run workspace clippy, xtask gates, and the named LSP integration
   comparison. Check feature and adapter cones, semantic token
   goldens and CLI and MCP transport goldens. Record rebuild counts
   and analysis latency as specified in the design.

## State on 3 December 2026

Survey recorded after the item 277 completion landed. The extraction
will follow verification of items 288 and 314.

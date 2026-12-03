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

Item 277 is complete. The first local extraction puts UTF-16 positions,
text-edit geometry, wire sessions, pattern components and the document
floor in `tcl-ide-model`. Diagnostic default-off and severity resolution
now belong to the policy builder. The module map tracks the core that
remains. Existing analysis types still supply the document-floor input.

The F5 adapter owns ILX navigation, BIG-IP configuration outlines, folds
and actions, model diagnostic conversion, and BIG-IP and APL token routing.
The adapter uses the current core for shared action, symbol and token
projection APIs. The core's normal manifest no longer names `tcl-bigip`.
The ssl::tcl adapter supplies declaration findings and overlap rules to
the hosts that register it. Diagnostic payloads and subjects are in
`tcl-ide-diagnostics`. The shared source walk is separated from
refactoring. The F5 adapter also supplies iRules declaration and object token
classifications. The core normal manifest has no direct BIG-IP, iRules
or ssl::tcl domain edge. The server installs the same contributor in
its full, range and coarse paths and its Salsa document and project
queries.

The local follow-up also moves source selection and dispatch structures,
formatting, document symbols and folding, name-edit geometry, graph
projections and the Tk preview model. CLI support, Spec Studio and the
BIG-IP query WASM host no longer resolve the old core directly. Registry
ingress helpers are shared by the catalogue and the legacy consumers,
and the retained analysis helpers belong to the editor model.

Cargo metadata resolved the new boundaries. Rustfmt and path checks
cover the moved files; the Rust compilation and suite comparisons are
pending. The core still owns standalone analysis and several feature groups.
The token legend, delta, action payload, SpecTcl notice action, source
ordering, retained document links and snippets have separate owners.

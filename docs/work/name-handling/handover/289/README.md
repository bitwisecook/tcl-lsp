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
Shared action, symbol and token projections come from the corresponding IDE
crates. Neither adapter has a normal dependency on `tcl-lsp-core`.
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

### Integrated draft

The formatter and minifier receive analysis from their hosts. Fresh formatting
checks its source budget before invoking the host for the normalised document
and retains the supplied registry snapshot and lexer configuration. The server
continues to pass its retained analysis. Document links, signature help, inlay
hints, event context, method navigation, expression refactorings, and file rename
proposals now have protocol-neutral entry points. Package surveys and preference
rules belong to the workspace crate. Class, invocation, and package advice
records and their source checks belong to the names crate.

The feature dependencies resolve without a normal BIG-IP, iRules or ssl::tcl
edge below the adapters. The workspace crate owns retained indexing, package
resolution and loader-source surveys. The host supplies index analysis with
the complete loader profile, configuration and entry frame. IDE names owns
current declaration selection, caller-frame and readonly variable queries,
method inventory selection, namespace ordering and command resolution.
The navigation crate owns implementation, type hierarchy, type definition
and the linked-editing projection. Native linked editing still requires
the host's existing rename-preparation check.


The assist crate owns completion, hover and source-view documentation. The
navigation crate also owns references, highlights, go-to-definition and
go-to-declaration. The edit crate owns expression and statement refactorings,
procedure and variable extraction and inlining, and variable-source rename
planning. Hosts provide the afterimage analyses where those providers need
them. CLI and MCP share standalone diagnostic analysis through CLI support.
The diagnostic fixtures obtain that analysis from the integration test host.

## State on 4 December 2026

The last core consumers now use the direct providers and host adapters.
The native server, CLI, MCP and database manifests omit the old core
package. `tcl-lsp-db` keeps its tracked display queries above the feature
projections at layer 7 rank 7. The source-route checks, crate rank
preflight, host lockfile resolution and CI path checks accompany the
extraction. Workspace Clippy passed with warnings denied at
`1a63110b`. All 50 xtask gates and the host lockfile check passed.
The full integration comparison is running against the recorded
native baselines `fe504447` and `2e1941cd`.

### Cargo dependency cones

The table counts distinct package name and version pairs, excluding the
provider itself, from the default-feature Cargo trees. The normal trees
of the eleven generic providers contain none of the BIG-IP, iRules, or
ssl::tcl crates.

| Provider | Normal | Normal, build and dev |
| --- | ---: | ---: |
| `tcl-ide-assist` | 80 | 82 |
| `tcl-ide-diagnostics` | 78 | 80 |
| `tcl-ide-edit` | 83 | 85 |
| `tcl-ide-f5` | 147 | 152 |
| `tcl-ide-format` | 73 | 75 |
| `tcl-ide-model` | 72 | 74 |
| `tcl-ide-names` | 73 | 75 |
| `tcl-ide-nav` | 80 | 82 |
| `tcl-ide-sslictcl` | 136 | 141 |
| `tcl-ide-symbols` | 74 | 76 |
| `tcl-ide-tokens` | 74 | 76 |
| `tcl-ide-views` | 74 | 76 |
| `tcl-ide-workspace` | 79 | 81 |

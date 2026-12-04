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

## Completed native integration comparison on 4 December 2026

The exact revision `1a63110b` ran all three requested native integration
packages with Tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0, Jim, and
the Tcl VM and Rust runtime runners built at that revision. The
`tcl-lsp-it` package is compared under its former suite key.

| Suite | Passed | Failed | Ignored | New vs. `fe504447` | New vs. `2e1941cd` |
|---|---:|---:|---:|---:|---:|
| `tcl-lsp-core-it` | 4222 | 1017 | 0 | 16 | 20 |
| `tcl-lsp-db-it` | 164 | 47 | 3 | 0 | 0 |
| `tcl-lsp-server-it` | 241 | 37 | 0 | 0 | 1 |

The 925 conformance cases have the same failing names as `fe504447`.
Item 566 already covers the four conformance names relative to
`2e1941cd`. Item 568 covers the server name relative to `2e1941cd`.
The pack visibility case in item 567 and the XC diagnostic pull in
item 569 passed in this run. The three ignored database cases are the
existing opt-in cases.

### Public core integration cases first failing in the item 289 comparison

The comparison is against the complete named `fe504447` integration run.
Several cases previously lived in internal unit targets outside that run.
The wider public coverage accounts for new failure names without establishing
that each failure was introduced by the crate move.

| Public check | Observed at `1a63110b` | Plan item |
|---|---|---:|
| `code_actions::original_package_suggestions::logical_package_hint_keeps_shared_written_colon_geometry` | `tools::missing` receives no package import for the selected namespace. A separate public test already failed for this source at `fe504447`. The migrated case stops before the alternate colon spellings. | 580 |
| `diagnostic_policy::default_off_codes_match_the_catalogue` | The default report disables W242. The catalogue declares both W155 and W242 off by default. The previous private test checked the existing constant outside the compared integration target. | 578 |
| `formatting::engine_boundaries::original_lambda_spacing_checks_nested_formals_before_emission` | The public formatter preserves the Tcl 8.4 source. The test expects lambda formatting, although Tcl 8.4.20 has no `apply` command. Tcl 8.5–9.1 and Jim expose it. | 579 |
| `package_resolver::command_offset_index_retains_the_first_complete_matching_segment` | The Tcl 8.4 public autoload request for the second entry `b` returns an empty file list. Tcl 8.4–9.1 and Jim construct both `auto_index` loader scripts. The old private offset-map assertion did not require the executed loader contract. | 580 |
| `refactor::extract_proc::render_call_braces_a_non_bare_captured_name` | Public extraction refuses to select a fresh proc slot because the current source command table is unknown. The old direct renderer case supplied the capture operands. | 581 |
| `refactor::if_to_switch::recheck_preserves_words_and_the_last_literal_default_pattern` | The conversion supplies no edits, leaving the `if` text and zero switch arms. The old fixture rendered and checked the postimage directly. The public path first checks for read traces. | 581 |
| `refactor::switch_to_dict::checks_the_dictionary_initialisation_and_result_command` | The public selection returns no proposal before the fixture reaches the dictionary initialiser or result command. | 581 |
| `refactor::switch_to_dict::switch_branch_values_keep_complete_original_variable_and_compound_words` | The public selection returns no proposal for the first variable-bearing arm. Preserve the source-word custody check without requiring eager evaluation of unselected values. | 581 |
| `completion_provider::filter_candidates_fuzzy_ranks_by_distance_then_name` | The special-variable merge returns the list in label order. Fuzzy priority is carried by each item’s `sort_text`; the new fixture fails before checking those values. | 574 |
| `completion_provider::literal_variable_completion_refuses_numeric_escape_donation_and_roundtrips_unicode` | The Tcl 8.4 item renders the four supplementary UTF-8 bytes as individual characters. Tcl 8.4.20 and 8.5.19 report that same stored variable name and resolve it. Tcl 8.6–9.1 and Jim retain the supplementary character. Exercise the applied edit against each oracle. | 574 |
| `definition_receiver_contracts::configured_method_heads_require_the_whole_variable_operand` | The retained-source query returns a static receiver for unbraced `$箱`. Tcl 8.4–9.1 leave that spelling literal and resolve `${箱}`. Jim resolves both. Check receiver classification or the definition result under the selected dialect. | 574 |
| `hover::irules_events::valid_events_apply_the_configured_release_lifecycle` | The first row expects an unconfigured heading. The public card uses the default BIG-IP placement floor of 16.1.0. The explicit release rows are unreached. | 575 |
| `hover::irules_events::valid_events_for_asm_profile_requirement` | The ASM policy card lacks the unconfigured heading expected by the fixture. The public document uses a default BIG-IP placement floor of 16.1.0. | 575 |
| `hover::variable_cards::var_hover_text_appends_proven_format_info` | The selected-variable card renders the inferred string type and omits format evidence. The baseline public hover already failed on the same script. | 576 |
| `semantic_tokens::irules_document::is_event_name_matches_event_shape` | The public provider emits an event token for `when lowercase`. A token's syntax classification and a valid event's catalogue metadata have different contracts. | 575 |
| `semantic_tokens::object_dispatch::loop_var_binding_uses_tcl_list_grammar_and_abstains_when_dynamic` | The public provider has no method token for the first `{pin other}` row. The fixture builds its unit separately from the retained analysis. A related collection-dispatch case already failed in the baseline. | 577 |

### CLI and MCP golden capture on 4 December 2026

The CLI capture at `1a63110b` wrote 5,155 records. On the same revision
the MCP golden harness sent lone surrogates for four raw fixtures
(`s04-invalid-utf8.tcl`, `s05-latin1.tcl`, `s07-utf16le.tcl` and
`s08-surrogate-bytes.tcl`). Each of the four tool calls on each fixture
timed out. The harness now decodes them with the same UTF-8 replacement
policy as the LSP capture. Every file remains in the comparison. This
exercises editor-text policy for MCP while the source-byte contracts remain
in the native integration suites. All 16 tool calls succeeded when the
corrected harness reran those four fixtures against the same MCP binary.
The complete corrected MCP capture and the base comparison follow below.

The complete `1a63110b` MCP capture wrote 9,956 records across all 55
shards. The baseline binaries built at `fe504447` and their complete
captures contain the same number of records on each surface. The
comparison found a `T100` change shared by the CLI and MCP on three W214
fixtures, recorded in item 589.

The golden comparison now gives a CLI invocation's aggregate summary and
its exit status distinct record identities. Both are present in the raw
captures, so the same outputs can be compared without recapture. The
harness's twelve tests pass, and the candidate self-comparison reads all
5,155 CLI and 9,956 MCP records.

The full CLI comparison against `fe504447` reports 368 changed records
and 736 diff lines. All changes share the cause tracked in item 589.
Sixteen level-argument `T100` findings disappear from twelve records.
The remaining changes are source-advice token ordinals, and every
retained token shifts by exactly the number of preceding removed advice
entries. Validation summaries and exit records agree.

The full MCP comparison changes 18 records in `analyze`, `validate` and
`review` across the same three fixtures and two profiles. The comparison
accounts for eight removed level-argument `T100` findings in each verb,
the corresponding diagnostic totals, and 24 source-advice token shifts.
The shifts account for earlier allocations in the same client session,
which invokes `analyze`, `validate`, `review` and `code_actions` in that
order. Every surviving diagnostic and code-action record otherwise
agrees. The isolated compiler revision check remains in item 589.

## Edit cost on 4 December 2026

The hosted item 259 probe ran locked workspace Clippy before and after
an inert source edit. All six commands succeeded. The measured hover
edit rebuilds `tcl-ide-assist`, `tcl-lsp-it`, `tcl-lsp-server`,
`tcl-lsp-server-it` and `tcl-mcp`. A BIG-IP model edit rebuilds
`tcl-ide-f5` as its only IDE crate. The worktree-cost records include
Cargo unit counts and elapsed times.
[Measurement](../../../build-test-cost/current-state.md#ide-hover-and-big-ip-model-edits)

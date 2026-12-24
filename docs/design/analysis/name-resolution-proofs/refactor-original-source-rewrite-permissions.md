# naming.refactor.original-source-rewrite-permissions

Kind: `implementation-contract`

## Problem statement

An original command spelling or selected handler does not prove equivalent operand evaluation, branch dispatch or a safe fresh temporary store. String-only helpers can rewrite a source procedure named expr/if/switch as a builtin or insert into an occupied or observed cell.

## Question

Do source rewrite helpers separate actual current handler/geometry advice from independently required expression, control-flow and fresh-store/insertion permissions?

## Conclusion

The common rewrite selector consumes actual Analysis, validates the whole source and full configuration, and uses the retained Registry/source traversal to select the corresponding conditional handler. Missing or shadowed targets refuse. Native structure advice does not grant transformation equivalence: expression bracing returns a no-edit obligation reason until its independent evaluation permission is supplied. Dictionary conversion stores the subject once, builds the dictionary from literal arm values and looks the key up only when it exists; it is declined when an arm value is computed, two arms are equal, the source spells either new variable, `dict` is unavailable, or the source gives a command the name of `set`, `dict`, `if` or `return`. A literal subject keeps the no-edit reason. Branch conversion keeps its control-flow obligation only where a trace cannot be ruled out: an `if` chain over one scalar and its `switch -exact` form give the same results and differ only in how often the scalar is read, which a read trace observes; a document that establishes a trace, or whose commands the checked source visit does not all cover, is refused. Explicitly selected Logical source advice retains its separate bounded transformation branch; hosted/native missing policy cannot reopen that branch from display text. Source correspondence supplies no Normal, runtime handler or inserted-cell capability. The separate exact-literal-expression bracing issuer can permit one static pure expression operand only after unchanged original argv, selected handler, compiler name effects, observer closure, checked native expression and independent braced-source decode correspondence all agree; structural handler advice alone still cannot issue that permission.

Logical source-rewrite selection preserves current selected effective argv and original operand origins. Captured prefix values remain readonly data and cannot borrow the position of a written clause word.

## Scope

Current if-to-switch, switch-to-dictionary and expression-bracing source adapters and their editor/MCP consumers. Fixed controls distinguish real selected Native structure from shadowed targets, stale source and occupied/observed temporary-cell scenarios. No Native transformed-program or passing Rust result is attached. The supported single-operand literal-bracing subset is documented in naming.refactor.original-literal-expression-bracing; broader expression substitution, functions, branch conversion and dictionary insertion retain separate missing permissions.

The source/software assertion definition establishes no execution or Native store/control-flow/evaluation equivalence. A current source selection does not replace independent insertion, movement, frame, observer or edit permission.

## Provider answers

### tcl8.4, tcl8.5, tcl8.6, tcl9.0, tcl9.1

Status: `observed`. Channel: script on standard input of the pinned reference `tclsh`. Version: tcl8.4 8.4.20; tcl8.5 8.5.19; tcl8.6 8.6.18; tcl9.0 9.0.4; tcl9.1 9.1.0.

Branch conversion only: [lsp-if-to-switch-preserved-results.md](../../../../evidence/tcl/lsp-if-to-switch-preserved-results.md) and [lsp-if-to-switch-read-count.md](../../../../evidence/tcl/lsp-if-to-switch-read-count.md). Expression bracing and dictionary conversion have no native observation attached.

### jim, bigip

Status: `not-tested`.

## Consumer bindings

- [rust/tcl-ide-edit/src/refactor/source_rewrite.rs](../../../../rust/tcl-ide-edit/src/refactor/source_rewrite.rs), `select`: Validate the actual source/configuration and selected conditional handler while retaining its distinct missing rewrite obligation.
- [rust/tcl-ide-edit/src/refactor/source_rewrite.rs](../../../../rust/tcl-ide-edit/src/refactor/source_rewrite.rs), `RewriteObligation`: Keep expression evaluation, control-flow equivalence and fresh store/insertion as separate source transformation permissions.
- `original_source_rewrites_require_current_handler_and_distinct_permissions` (linked): Actual Native selected handlers yield disabled no-edit obligations; stale/shadowed targets do not transform while separately selected Logical authoring remains supported. [rust/tcl-lsp-it/tests/core_units/refactor.rs](../../../../rust/tcl-lsp-it/tests/core_units/refactor.rs)
- `original_dictionary_conversion_does_not_insert_into_an_existing_or_observed_cell` (linked): Dictionary conversion cannot use structural advice to insert an arbitrary temporary into an occupied or observed cell. [rust/tcl-lsp-it/tests/core_units/refactor.rs](../../../../rust/tcl-lsp-it/tests/core_units/refactor.rs)

- [rust/tcl-ide-edit/src/refactor/source_rewrite.rs](../../../../rust/tcl-ide-edit/src/refactor/source_rewrite.rs), `select`: Consume authentic selected effective argv/origins and current source context while keeping captured values outside written clause/edit positions.
- `logical_source_rewrite_keeps_captured_values_outside_written_clause_positions` (linked): Actual document-backed refactors share CurrentSourceContext and original source-command geometry; source rewrites and Logical setters consume authentic selected schema/effective argv/origins. Captured operands remain data without current editable words. Data-group actual route retains complete supplied Logical source currency, selected If/Switch clause layout and original Set/Return arm horizons, actual proposed output availability/current descriptor identity; explicit standalone authoring APIs remain separate. Native movement/store/Normal/frame/control-flow/evaluation/edit refusal gates remain independent. No native-provider or software execution promotion. Current source definition only; execution and Native edit-equivalence outcomes remain independent. [rust/tcl-lsp-it/tests/core_units/refactor.rs](../../../../rust/tcl-lsp-it/tests/core_units/refactor.rs)

These source bindings establish no executed assertion result; exact software outcomes belong to the independently pinned Rust validation receipts.

## Source-action obligation boundary

Logical declaration applicability does not discharge expression evaluation,
control-flow evaluation, or fresh-store/insertion obligations. The common
selector retains all three for every source domain. Expression bracing may
produce edits only through the existing independently checked original literal
expression bracing issuer; unsupported Logical advice yields the same explicit
no-edit obligation. No public request, selected schema, or declaration Boolean
is an authoring-intent or evaluation-equivalence receipt.

All earlier tests and assertions are retained. Historical Logical tests that
require unconditional edits or a cleared obligation conflict with this boundary
and are not claimed passing or corrected by changing their premises. The added
`source_action_obligation_tests::logical_declaration_advice_retains_each_independent_rewrite_obligation`
control is unexecuted. No Native issuer or execution permission is broadened.

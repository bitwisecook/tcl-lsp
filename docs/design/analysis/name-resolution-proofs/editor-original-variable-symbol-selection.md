# naming.editor.original-variable-symbol-selection

Kind: `implementation-contract`

## Problem statement

Opaque sibling variable names can share a reporting spelling. A readonly editor provider could select the wrong declaration/reference or accept coordinates from a source that changed after analysis.

## Question

Does the shared variable editor selector retain opaque slot identity and complete original-source currency after reporting qualified names are removed?

## Conclusion

The shared selector checks the complete source image and retained grammar before issuing an original occurrence. Exact typed symbol equality selects declaration/reference spans and readonly hover counts; stale source and retained-but-unavailable operands are terminal. The fixed source assertion distinguishes surrogate D800/D801 siblings after clearing reporting names and rejects a same-width whole-source change. This is an implementation binding, not an executed test or a native cell/value/type proof.

## Scope

Core readonly source navigation/occurrence-count-summary contract for one C8.6 document containing escaped surrogate sibling names. The test asserts one declaration, one reference, optional declaration inclusion and source-only hover counts. No variable value, normal completion, runtime alias, frame lifetime or editable rename plan is supplied.

## Provider answers

### tcl8.4, tcl8.5, tcl8.6, tcl9.0, tcl9.1, jim, bigip

Status: `not-tested`.

This readonly editor integration is a Rust implementation invariant; no native provider observation answers this question.

## Consumer bindings

- [rust/tcl-ide-names/src/variable_symbol.rs](../../../../rust/tcl-ide-names/src/variable_symbol.rs), `select`: Selects only authentic current-source occurrences and makes retained unknowns terminal.
- [rust/tcl-ide-names/src/variable_symbol.rs](../../../../rust/tcl-ide-names/src/variable_symbol.rs), `occurrences`: Compares actual typed variable symbols independently of optional reporting keys.
- [rust/tcl-ide-names/src/variable_symbol.rs](../../../../rust/tcl-ide-names/src/variable_symbol.rs), `declaration_spans`: Projects exact declaration-name source extents.
- [rust/tcl-ide-names/src/variable_symbol.rs](../../../../rust/tcl-ide-names/src/variable_symbol.rs), `reference_spans`: Projects source occurrence extents with explicit declaration inclusion.
- [rust/tcl-ide-names/src/variable_symbol.rs](../../../../rust/tcl-ide-names/src/variable_symbol.rs), `hover_text`: Renders the original name through retained policy/grammar and readonly source counts, without value/type inference.
- `original_variable_editor_selection_uses_bytes_and_complete_source_currency` (linked): The public variable selector distinguishes opaque siblings, checks declaration, reference and hover counts, and refuses stale source. The reporting-map erasure check has no public counterpart. [rust/tcl-lsp-it/tests/core_units/variable_symbol.rs](../../../../rust/tcl-lsp-it/tests/core_units/variable_symbol.rs)

## Evidence

- [rust/tcl-ide-names/src/variable_symbol.rs](../../../../rust/tcl-ide-names/src/variable_symbol.rs)

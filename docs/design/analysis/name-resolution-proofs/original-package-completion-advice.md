# naming.core.original-package-completion-advice

Kind: `implementation-contract`

## Problem statement

A completion caller can supply a profile label that differs from the retained document context, and reporting package/version fields cannot authenticate a package-purpose name or requirement floor.

## Question

Does package completion read the document’s complete retained availability context and genuine original package/requirement operands while keeping package loading independent?

## Conclusion

DocumentFloor borrows ResolvedAnalysisInput::availability_context rather than replacing it with a caller profile. Package advice matches the authentic package-purpose key and exact current complete-source/configuration owner of original requirements. Reporting names, versions and requirement strings cannot replace those operands. Alternative version requirements preserve their least admitted floor; independent unconditional requirements combine by their greatest floor, while conditional/control-flow requests cannot establish an unconditional package suggestion. Ambient authoring context remains independently retained. Primary completion shares these owners and refuses changed complete source.

## Scope

Readonly package catalogue and version-floor advice only. Genuine original package/requirement Inputs, erased or changed reporting names, caller-profile disagreement, foreign-source rows and conditional/version alternatives are linked Rust coverage. No package loader, installed provider, actual version, command publication, runtime lookup, evaluation, Normal or edit grant follows. An independently selected explicit lexical compatibility branch remains separate.

## Provider answers

### tcl8.4, tcl8.5, tcl8.6, tcl9.0, tcl9.1, jim, bigip

Status: `not-tested`.

This is a Rust source-consumer implementation contract. No native provider observation or executed Rust result is attached; selected source advice supplies no physical native or runtime authority.

## Consumer bindings

- [rust/tcl-compiler/src/analyser/input.rs](../../../../rust/tcl-compiler/src/analyser/input.rs), `ResolvedAnalysisInput::availability_context`: Borrow the complete actual retained authoring context without recreating it from a caller profile label.
- [rust/tcl-lsp-core/src/document_floor.rs](../../../../rust/tcl-lsp-core/src/document_floor.rs), `DocumentFloor`: Match current genuine package-purpose and requirement operands and preserve independently retained ambient/conditional/floor bounds.
- [rust/tcl-lsp-core/src/completion.rs](../../../../rust/tcl-lsp-core/src/completion.rs), `completions`: Consume package/floor advice from the current analysis and its retained context before presenting catalogue suggestions.
- [rust/tcl-lsp-core-it/tests/core_units/document_floor.rs](../../../../rust/tcl-lsp-core-it/tests/core_units/document_floor.rs#L23), `original_package_advice_keeps_actual_context_and_original_requirement_units` (linked): Public `for_spec` retains the current source floor when reporting fields change. Private package-advisability checks for fabricated or foreign rows and caller-profile substitution lack direct coverage here.
- [rust/tcl-lsp-core-it/tests/core_units/document_floor.rs](../../../../rust/tcl-lsp-core-it/tests/core_units/document_floor.rs#L52), `original_package_advice_preserves_alternative_floor_and_conditional_bounds` (linked): Public `for_spec` retains the alternative lower bound and conditional pin floor. Rejection by the private package-advisability check lacks direct coverage.
- [rust/tcl-lsp-core-it/tests/core_units/completion.rs](../../../../rust/tcl-lsp-core-it/tests/core_units/completion.rs#L1234), `original_package_completion_uses_retained_context_and_ignores_reported_names` (linked): Current original Tk advice survives altered reporting names and a foreign caller profile while changed whole source withdraws completion.

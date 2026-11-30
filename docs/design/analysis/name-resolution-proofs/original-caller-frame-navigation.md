# naming.core.original-caller-frame-navigation

Kind: `implementation-contract`

## Problem statement

A fresh compatibility Realm or reporting scope can replace the actual source input, namespace or caller frame and cross a nested frame.

## Question

How do caller-variable navigation candidates retain the full actual source input, configuration and namespace through typed caller templates without granting upvar stores or entered cells?

## Conclusion

The shared caller-frame projection consumes the complete retained analysis input and genuine SourceStructure command/body words. Typed Compiler caller templates select same-frame source reference extents; namespace, whole source, full configuration and ContextRegistry generation remain current. NavigationVariable accepts a declaration-backed original symbol or a sealed caller-frame source template. Orphan roots and display names do not become candidates. Original-only rename selection remains separate. The integrated caller-frame reference component uses that same actual retained Registry/input and genuine read/call geometry. A foreign resolution Registry, changed full source or absent input cannot rebuild a nominal caller scan.

## Scope

Rust readonly navigation advice only. No successful upvar store, actual frame entry, physical cell, contents, native operand, Normal or editable reference coverage is granted.

## Provider answers

### tcl8.4, tcl8.5, tcl8.6, tcl9.0, tcl9.1, jim, bigip

Status: `not-tested`.

No interpreter observation establishes this Rust source-selection invariant.

## Consumer bindings

- [rust/tcl-lsp-core/src/caller_frame.rs](../../../../rust/tcl-lsp-core/src/caller_frame.rs), `caller_frame_bindings`: Retain actual source input/configuration/namespace when selecting typed caller-frame source templates.
- [rust/tcl-lsp-core/src/caller_frame.rs](../../../../rust/tcl-lsp-core/src/caller_frame.rs), `original_caller_read_spans`: Consume already selected caller bindings and preserve genuine same-frame variable-root extents.
- [rust/tcl-lsp-core/src/variable_symbol.rs](../../../../rust/tcl-lsp-core/src/variable_symbol.rs), `NavigationVariable`: Keep declaration-backed symbols and sealed caller-frame source candidates separate from original-only rename selection.
- [rust/tcl-compiler/src/command_binding/conditional_body.rs](../../../../rust/tcl-compiler/src/command_binding/conditional_body.rs), `SourceCallerFrameInvocationTemplate`: Retain the original Registry frame layout and complete original body correspondence without successful binding or frame entry.
- [rust/tcl-lsp-core-it/tests/core_units/caller_frame.rs](../../../../rust/tcl-lsp-core-it/tests/core_units/caller_frame.rs#L630), `original_caller_templates_keep_full_input_bom_namespace_and_source_currency` (linked): In all five C Tcl fixtures, public definition and hover preserve the caller binding and ::N::setdef label after reporting maps are cleared. A current clone agrees, while changed source or BOM handling and an equivalent foreign context withdraw definition results.
- [rust/tcl-lsp-core-it/tests/core_units/caller_frame.rs](../../../../rust/tcl-lsp-core-it/tests/core_units/caller_frame.rs#L683), `original_caller_reference_geometry_does_not_cross_a_nested_frame` (linked): Public references select the call and the two same-frame variable roots, excluding the matching root inside the nested procedure.
- [rust/tcl-lsp-core-it/tests/core_units/variable_symbol.rs](../../../../rust/tcl-lsp-core-it/tests/core_units/variable_symbol.rs#L188), `original_navigation_keeps_caller_templates_separate_from_unbound_symbols` (linked): Public reference navigation returns two sites with the declaration, one site without it, and no sites for stale source. Reporting-map erasure, independent readonly advice and non-caller upvar controls lack direct coverage in this test.
- Coverage gap for `caller_frame_reference_component_keeps_retained_registry_and_input`. Former check: Genuine current custom Registry and original caller read/call words retain two source references; foreign Registry, missing input and changed image refuse. No executed variable link or current cell is inferred. [Implementation](../../../../rust/tcl-lsp-core/src/references.rs)

# naming.source.original-refactor-command-selection

Kind: `implementation-contract`

## Problem statement

A refactor selecting body commands through String-only Registry queries can retain the outer declaration instead of the inner command. Reconstructing a body from a decoded value can also invent source coordinates.

## Question

Can a refactor select the innermost command from authentic current source body geometry without acquiring execution or edit authority?

## Conclusion

The original command finder delegates body, lambda, substitution and command geometry to the shared source structure and Registry source-schema owners under the actual retained analysis and full current source configuration. It selects the innermost unambiguous command and rejects a changed owning source. Reporting maps do not supply missing body roles or lexical extents. Decoded quoted body values do not become original inner source commands. The selected command is readonly source geometry; callers must independently establish frame, current cells, Normal execution, store preservation, motion and edit eligibility.

Logical inline-call selection retains actual current original procedure/body regions under the supplied source owner instead of treating detached body text or a reporting name as a declaration receipt.

## Scope

Rust readonly refactor selection contract. Six selected C/Jim source profiles exercise an actual procedure body with erased reports; separate lambda and command-substitution controls retain their own extents. This selection supplies no physical frame, executed script, native object, runtime success or appliance context.

The linked assertion definition supplies no executed outcome, Native frame/body entry, completed call or safe inlining licence. Independent formal binding, read/effect, observer and edit requirements remain in force.

## Provider answers

### tcl8.4, tcl8.5, tcl8.6, tcl9.0, tcl9.1, jim, bigip

Status: `not-tested`.

This is a Rust implementation contract; no native or appliance observation for this question is attached.

## Consumer bindings

- [rust/tcl-lsp-core/src/refactor/source_command.rs](../../../../rust/tcl-lsp-core/src/refactor/source_command.rs), `find_original_command_at`: Select innermost unambiguous authentic current command geometry without interpreting its head as a name or donating an edit permission.
- [rust/tcl-lsp-core/src/source_structure.rs](../../../../rust/tcl-lsp-core/src/source_structure.rs), `SourceStructure`: Own bounded Body, Lambda, expression and bracket source extents through the retained source-role schema and actual parser configuration.
- [rust/tcl-compiler/src/registry_invocation/source_structure.rs](../../../../rust/tcl-compiler/src/registry_invocation/source_structure.rs), `source_registry_words`: Keep source schema, complete original operand producers, actual context and conditional applicability separate from execution facts.
- Selects the actual nested setter after procedure, invocation and variable reports are cleared across six profiles, and rejects a full-source change elsewhere at the same cursor. [`original_command_cursor_uses_actual_body_geometry_after_reports_are_erased`](../../../../rust/tcl-lsp-core-it/tests/core_units/refactor.rs#L172)
- Keeps lambda-body and command-substitution positions distinct and does not treat a decoded quoted body value as original inner command geometry. [`original_command_cursor_keeps_lambda_and_substitution_extents_separate`](../../../../rust/tcl-lsp-core-it/tests/core_units/refactor.rs#L210)

- [rust/tcl-lsp-core/src/refactor/inline_proc.rs](../../../../rust/tcl-lsp-core/src/refactor/inline_proc.rs), `original_inline_body`: Select genuine current original procedure/body regions through supplied Logical source context; body source alone cannot certify Native frame or rewrite permission.
- A nested call in a selected alias body is rewritten, while the apparent call in data passed to a shadowed command produces no action. Private selected-command span and frame-region assertions were removed. [`logical_inline_selects_nested_source_calls_and_ignores_lambda_arguments`](../../../../rust/tcl-lsp-core-it/tests/core_units/refactor/inline_proc_original_boundaries.rs#L51)

These source bindings establish no executed assertion result; exact software outcomes belong to the independently pinned Rust validation receipts.

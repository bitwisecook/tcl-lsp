# naming.editor.original-declaration-wire-identity

Kind: `implementation-contract`

## Problem statement

Editor consumers need a declaration identity that keeps opaque names, repeated declarations, member sides and independent document ownership separate.

## Question

How can readonly declaration metadata and compact editor wire locators retain complete source ownership without constructing an original naming input or runtime capability?

## Conclusion

OriginalDeclarationIdentity is issued from current original metadata and retains its URI, complete source image, scanner configuration, role and allocation sites. A bounded OriginalDeclarationRegistry resolves a compact token only by rechecking that full receipt against current metadata; labels, ranges and deserialized tokens supply no naming or dispatch authority.

## Scope

This is a Rust source metadata and wire identity contract. Procedure and class publications, static or computed member declarations, property declarations and nameless lifecycle syntax retain distinct purposes. Literal API values use selected native document ingress solely for readonly publication matching. No interpreter execution, installed command, writable edit, lifecycle absence or native object-header result is asserted.

## Provider answers

### tcl8.4, tcl8.5, tcl8.6, tcl9.0, tcl9.1, jim, bigip

Status: `not-tested`.

This precise Rust source contract has no native execution receipt.

## Consumer bindings

- [rust/tcl-ide-model/src/source_declaration.rs](../../../../rust/tcl-ide-model/src/source_declaration.rs), `OriginalDeclarationIdentity`: Retain independently current URI/image/configuration and genuine original declaration allocation/side/producer metadata for readonly source consumers.
- [rust/tcl-ide-nav/src/declaration_registry.rs](../../../../rust/tcl-ide-nav/src/declaration_registry.rs#L149), `OriginalDeclarationRegistry`: Resolve bounded wire locators by full receipt revalidation; token parsing grants no naming or runtime authority.
- [rust/tcl-compiler/src/source_graph.rs](../../../../rust/tcl-compiler/src/source_graph.rs#L56), `invocation_targets_declaration_in`: Match authentic independent consuming and declaring sources using positioned original input/lookup and selected allocation; direct references additionally retain called slot and policy.
- [rust/tcl-ide-names/src/declarations.rs](../../../../rust/tcl-ide-names/src/declarations.rs#L98), `literal_name_matches_publication`: Apply selected native document ingress to literal Unicode API values for readonly root publication matching without fabricating an original operand.
- [rust/tcl-compiler/src/command_binding/command_reference.rs](../../../../rust/tcl-compiler/src/command_binding/command_reference.rs), `matches_original_invocation_site`: Expose only the retained reference issuance/site correspondence, without widening source bindings.
- [rust/tcl-ide-names/src/call_resolution/called_procedure.rs](../../../../rust/tcl-ide-names/src/call_resolution/called_procedure.rs#L355), `resolve_proc_target_at`: Select the actual current original procedure publication before projecting readonly metadata; reporting names and spans cannot choose it.
- Current wire handles reselect opaque and repeated declarations. Stale source/configuration, foreign URI and forged handles refuse. Reporting-map erasure was removed. [`original_declaration_handles_reselect_complete_source_uri_and_scanner`](../../../../rust/tcl-lsp-it/tests/core_units/original_declaration/core_tests.rs#L114)
- Actual lookup ownership selects the opaque declaration allocation and stale source refuses. Direct mutation of cloned lookup and reporting fields was removed. [`original_declaration_reference_matching_keeps_opaque_slots_and_actual_lookup_owners`](../../../../rust/tcl-lsp-it/tests/core_units/original_declaration/core_tests.rs#L71)
- Public declaration navigation follows the authentic counted procedure publication under the independently selected models and refuses changed source or grammar. Counterfeit report and class metadata controls were removed from this case. [`original_proc_and_class_selection_uses_current_typed_publications`](../../../../rust/tcl-lsp-it/tests/core_units/definition/procedure_navigation.rs#L56)

## Evidence

- [rust/tcl-ide-nav/src/declaration_registry.rs](../../../../rust/tcl-ide-nav/src/declaration_registry.rs#L149)
- [rust/tcl-compiler/src/command_binding/command_reference.rs](../../../../rust/tcl-compiler/src/command_binding/command_reference.rs)

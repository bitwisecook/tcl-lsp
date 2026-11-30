# naming.tcloo.original-declared-self-method-caller-template

Kind: `implementation-contract`

## Problem statement

An unentered constructor has authentic lexical class/member/body ownership and no allocated receiver. A declared-self call can require a source mixin member beyond the current declaration table, while caller-variable navigation must retain conditional applicability.

## Question

Can a genuine source self-call retain conditional caller-name template advice through the shared complete source MRO without an entered receiver?

## Conclusion

A separate sealed readonly template retains exact original call/read declaration, source Registry vector, selected source member/body recipe and independently parsed byte formal topology. The actual entered-method template remains separate.

## Scope

C Tcl86/C90/C91 source-only instance member/constructor declaration contexts with complete original source/configuration/Registry input and unique complete source MRO. Missing or ambiguous ancestors, known shadows, foreign source, nested unrelated frames and occupied unsupported member routes decline. No installed method, Native receiver, completed write, full reference coverage or edit permission follows; Logical/vendor purposes remain unsupported.

## Provider answers

### tcl8.4, tcl8.5, tcl8.6, tcl9.0, tcl9.1, jim, bigip

Status: `not-tested`.

No native process receipt for this declaration-only implementation question.

## Consumer bindings

- [rust/tcl-compiler/src/command_binding/source_declared_method_template.rs](../../../../rust/tcl-compiler/src/command_binding/source_declared_method_template.rs), `AnalysisResult::original_declared_self_method_template`: One source-only issuer over authentic lexical declaration context, both original body recipes, complete source Registry vector and canonical source MRO/formal owners.
- [rust/tcl-lsp-core/src/caller_frame.rs](../../../../rust/tcl-lsp-core/src/caller_frame.rs), `bindings_from_declared_self_dispatch`: Source-only conditional navigation scans the same original callee body and byte parameters; reporting labels never select identity.
- [rust/tcl-compiler/src/command_binding/source_declared_method_template.rs](../../../../rust/tcl-compiler/src/command_binding/source_declared_method_template.rs), `command_binding::source_declared_method_template::tests::original_declared_self_template_uses_source_mixin_without_entering_a_receiver` (linked): Source mixin member and literal argv mapping survive UI class inventory removal while genuine actual receiver selection remains unavailable.
- [rust/tcl-compiler/src/command_binding/source_declared_method_template.rs](../../../../rust/tcl-compiler/src/command_binding/source_declared_method_template.rs), `command_binding::source_declared_method_template::tests::original_declared_self_template_declines_unknown_relations_shadow_and_foreign_source` (linked): Missing source provider, unrelated nested proc frame, known head shadow and foreign complete image decline.
- [rust/tcl-lsp-core-it/tests/core_units/caller_frame.rs](../../../../rust/tcl-lsp-core-it/tests/core_units/caller_frame.rs#L1097), `a_mixin_method_reached_by_my_dispatch_binds_its_literal_target` (linked): The selected constructor template names NameProcess, its dispatch head spans the original my, and inferred caller traits record the written literal binding. Adjacent negative controls cover unrelated names and a method without an upvar.

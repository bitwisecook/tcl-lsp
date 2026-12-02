# naming.core.original-registry-context-completion

Kind: `implementation-contract`

## Problem statement

Nominal command spelling and a source argument count can choose an unrelated completion member when aliases insert operands, expansion changes argv or an inner command is shadowed. A rendered profile does not supply the current full availability context.

## Question

How does command-context completion retain current original effective ordinals and its independent hosted source schema?

## Conclusion

The primary context completion selector requires actual whole source/channel/configuration and the retained Registry/ResolvedContext. It consumes the shared original invocation traversal and unanimous effective command/argument origins, preserving captured prefix and expansion ordinals. Hosted completion uses its genuine guarded conditional Registry vector and authored source units independently of C/Jim argv recipes. Member, option and argument suggestions use the selected context query only after that source selection. Known shadowing and stale or unavailable owners remain terminal, and an inner command cannot borrow the outer schema. The output supplies contextual source suggestions only, without handler implementation, effects, Normal, native lookup or runtime/edit authority. Current source completion uses the common complete source receipt and clones the authentic selected per-point descriptor, retaining its effective arguments and original captured/written origins. Actual available package/subcommand/option surfaces govern proposals; an equal command store or stale source cannot donate current options. Option values consume only the selected available option table after the shared original outer and nested selector path gate. Missing, dynamic or unknown nested selectors cannot borrow sibling-form option unions. Hosted and ordinary source projections retain their existing full input/configuration/context owners; withheld option vocabulary does not suppress unrelated event or subcommand advice.

## Scope

Current primary Core command-context completion for native original argv, independent hosted source schema and explicit lexical advice. Fixed controls use actual handler/alias/expansion ordinals, whole-source and Registry counterfactuals, and hosted nested source candidates. No native-provider or passing Rust receipt is attached. Two additional completion controls are unexecuted software contracts. Suggested options/source values do not establish an actual Native command, successful invocation/evaluated argv, table freshness, handler/frame or edit permission.

## Provider answers

### tcl8.4, tcl8.5, tcl8.6, tcl9.0, tcl9.1, jim, bigip

Status: `not-tested`.

This is a Rust source-consumer implementation contract. No native provider observation or executed Rust result is attached; selected source advice supplies no physical native or runtime authority.

## Consumer bindings

- [rust/tcl-lsp-core/src/completion/original_context.rs](../../../../rust/tcl-lsp-core/src/completion/original_context.rs), `items`: Use exact selected descriptor, original effective active ordinal and actual complete package/version/option availability for conditional completion proposals.
- [rust/tcl-lsp-core/src/completion/original_context.rs](../../../../rust/tcl-lsp-core/src/completion/original_context.rs), `select`: Capture current whole source/metadata, clone the genuine selected per-point descriptor, and retain effective operands/captured origins instead of selecting a nominal spelling again.
- [rust/tcl-lsp-core/src/original_invocation.rs](../../../../rust/tcl-lsp-core/src/original_invocation.rs), `registry_commands_in_source`: Retain complete original word traversal, effective argv and source origins shared with other consumers.
- [rust/tcl-lsp-core/src/original_invocation.rs](../../../../rust/tcl-lsp-core/src/original_invocation.rs), `selected_vendor_registry_words_at`: Use guarded conditional hosted metadata with its own complete vector/policy/context, without a C/Jim source input conversion.
- [rust/tcl-registry/src/resolved_invocation.rs](../../../../rust/tcl-registry/src/resolved_invocation.rs), `authored_source_available_options`: Project only the original selected outer/nested option surface under its existing availability owner.
- [rust/tcl-compiler/src/registry_invocation/vendor_advice.rs](../../../../rust/tcl-compiler/src/registry_invocation/vendor_advice.rs), `source_completion_options`: Revalidate complete original hosted source/configuration/context/vector before projecting readonly option metadata.
- [rust/tcl-lsp-core-it/tests/core_units/completion.rs](../../../../rust/tcl-lsp-core-it/tests/core_units/completion/original_context.rs#L130), `original_context_completion_preserves_actual_handler_and_effective_ordinals` (linked): Public completion offers `alnum` for the selected ordinary and aliased handlers. The private static-expansion ordinal and its suggestion lack direct coverage.
- [rust/tcl-lsp-core-it/tests/core_units/completion.rs](../../../../rust/tcl-lsp-core-it/tests/core_units/completion/original_context.rs#L172), `original_context_completion_rejects_stale_owners_and_keeps_hosted_schema` (linked): The current hosted event slot offers HTTP_REQUEST at both the written prefix and the empty operand position. Reusing analysis for changed source withdraws the suggestion. The retained test lacks separate foreign-Registry and nested-scope checks.
- [rust/tcl-lsp-core-it/tests/core_units/completion.rs](../../../../rust/tcl-lsp-core-it/tests/core_units/completion/original_context.rs#L189), `original_logical_completion_uses_actual_availability_and_captured_ordinals` (linked): Current Logical completion offers alnum for both the selected handler and its alias with a captured subcommand. Older availability and a same-spelling custom procedure withhold the suggestion.
- [rust/tcl-lsp-core-it/tests/core_units/completion.rs](../../../../rust/tcl-lsp-core-it/tests/core_units/completion/original_context.rs#L96), `original_completion_switches_use_actual_option_surface_and_current_source` (linked): Option completion uses the actual current source/context/available option surface. Stale owners produce no public candidates, which leaves the private helper’s inapplicability state unobserved.
- [rust/tcl-registry/src/resolved_invocation.rs](../../../../rust/tcl-registry/src/resolved_invocation.rs), `resolved_invocation::tests::source_completion_options_keep_selected_form_and_surface` (linked): Sibling forms and unavailable surfaces cannot donate option descriptors.
- [rust/tcl-registry/src/resolved_invocation.rs](../../../../rust/tcl-registry/src/resolved_invocation.rs), `resolved_invocation::tests::source_completion_options_require_actual_nested_selector` (linked): Actual namespace ensemble create/configure options remain available; missing, dynamic and unknown nested selectors refuse.
- [rust/tcl-lsp-core-it/tests/core_units/completion.rs](../../../../rust/tcl-lsp-core-it/tests/core_units/completion/original_context.rs#L235), `source_option_value_completion_keeps_selected_options_and_currency` (linked): Current fconfigure -blocking offers true. Changing the source channel from stdout to stderr while keeping the analysis withdraws the suggestion.

## Evidence

- [rust/tcl-registry/src/resolved_invocation.rs](../../../../rust/tcl-registry/src/resolved_invocation.rs)
- [rust/tcl-compiler/src/registry_invocation/vendor_advice.rs](../../../../rust/tcl-compiler/src/registry_invocation/vendor_advice.rs)
- [rust/tcl-lsp-core/src/completion/original_context.rs](../../../../rust/tcl-lsp-core/src/completion/original_context.rs)

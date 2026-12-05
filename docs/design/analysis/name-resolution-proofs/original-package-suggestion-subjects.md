# naming.core.original-package-suggestion-subjects

Kind: `implementation-contract`

## Problem statement

A package hint can be suggested for a displayed head even after aliases, stale source or message-only diagnostics disconnect it from the emitting call. Textual package-require scanning also misses escaped original package values and can conflate opaque package keys. A reviewed loading suggestion needs its genuine unresolved subject and canonical package-purpose keys.

## Question

Do package suggestions retain the genuine original unresolved head/lookup and canonical source package requirements instead of reconstructing evidence from reporting strings?

## Conclusion

Known original heads require exact current Input, positioned lookup and the emitting W123 UnresolvedCommand subject with the same Key and lookup. Unanimous package ownership from actual context-selected namespace descriptors supplies a hint under the selected native command geometry; it proves neither a loader nor callable command. Existing requirements are compared by SourcePackageName NativePackageNameKey, while missing original source operands withdraw the answer. Text ContextDiagnostic ranges and messages cannot supply an original issuer.

## Scope

Original static command heads under a selected native recipe and a genuine typed unresolved diagnostic. Readonly computed or expanded heads do not acquire this static suggestion. Source key and policy, package loading, catalogue assistance and actual command presence remain independent. Logical-only profiles retain their explicit bounded legacy advice. Jim flat keys are not reparsed as C namespace holders.

## Provider answers

### tcl8.4, tcl8.5, tcl8.6, tcl9.0, tcl9.1, jim, bigip

Status: `not-tested`.

This is a current Rust implementation contract. No native provider observation or test execution is claimed for this precise consumer question.

## Consumer bindings

- [rust/tcl-diagnostics/src/analyser/diagnostic_subject.rs](../../../../rust/tcl-diagnostics/src/analyser/diagnostic_subject.rs), `SourceUnresolvedCommandSubject`: Retain the genuine emitting static name producer and original positioned binding.
- [rust/tcl-binding/src/signature_scan/original_name.rs](../../../../rust/tcl-binding/src/signature_scan/original_name.rs), `SourcePackageName`: Retain original Input independently of the canonical selected package-purpose key.
- [rust/tcl-ide-edit/src/code_actions/package_suggestions.rs](../../../../rust/tcl-ide-edit/src/code_actions/package_suggestions.rs#L195), `missing_package_for_head_at`: Join the current original head, its issuer and canonical requirements before suggesting reviewed package loading.
- [rust/tcl-lsp-it/tests/core_units/code_actions.rs](../../../../rust/tcl-lsp-it/tests/core_units/code_actions/original_package_suggestions.rs#L41), `original_package_hint_uses_written_units_and_issuer_after_reporting_clear` (linked): Require the opaque original head to survive mutated reporting labels/messages; reject stale source and text-only diagnostic donation.
- [rust/tcl-lsp-it/tests/core_units/code_actions.rs](../../../../rust/tcl-lsp-it/tests/core_units/code_actions/original_package_suggestions.rs#L85), `original_package_hint_requires_own_lookup_and_canonical_package_key` (linked): Reject a removed lookup and suppress a require through the canonical escaped package key despite changed reporting name.

## Evidence

- [rust/tcl-ide-edit/src/code_actions/package_suggestions.rs](../../../../rust/tcl-ide-edit/src/code_actions/package_suggestions.rs)

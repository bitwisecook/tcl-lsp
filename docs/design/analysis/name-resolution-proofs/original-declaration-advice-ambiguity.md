# naming.consumer.original-declaration-advice-ambiguity

Kind: `implementation-contract`

## Problem statement

A source declaration query can find multiple authentic definitions of the same original name. Choosing the final reporting entry would turn ambiguous declaration advice into a claimed dispatch target.

## Question

Does original procedure declaration advice decline multiple authentic candidates instead of choosing a redefinition by reporting order?

## Conclusion

The procedure advice helper uses the actual original call operand and its retained namespace scope. It returns a declaration only when the original candidate vector contains exactly one entry; two genuine redefinitions yield no advice, independently of a counterfactual reporting label. Missing original input in Native mode does not enter lexical fallback. Positioned implementation receipts remain the separate owner of actual call targets.

## Scope

Rust readonly local procedure declaration advice. The fixed test has one actual call and two original definitions under the same source name and namespace. It does not assert native redefinition execution, installed command identity, reference edit permission or cross-document provider completeness.

## Provider answers

### tcl8.4, tcl8.5, tcl8.6, tcl9.0, tcl9.1, jim, bigip

Status: `not-tested`.

This precise Rust source contract has no native execution receipt.

## Consumer bindings

- [rust/tcl-ide-names/src/call_resolution/called_procedure.rs](../../../../rust/tcl-ide-names/src/call_resolution/called_procedure.rs#L44), `proc_visible_from_namespace`: Use genuine original operand and scope for unique declaration advice; retain positioned dispatch and explicit lexical compatibility as separate purposes.
- Coverage gap. The private ambiguity assertion for two competing declaration owners has no public equivalent. [rust/tcl-ide-names/src/call_resolution/called_procedure.rs](../../../../rust/tcl-ide-names/src/call_resolution/called_procedure.rs#L44)

## Evidence

- [rust/tcl-ide-names/src/call_resolution/called_procedure.rs](../../../../rust/tcl-ide-names/src/call_resolution/called_procedure.rs#L44)

# naming.core.original-own-object-completion

Kind: `implementation-contract`

## Problem statement

One allocated instance can override a class method while a sibling still uses the class entry. The class-object table, reporting object label and final configuration walk cannot identify the current own method. Applicability needs the actual post-argument receiver/own-table generation and a separate canonical declaration join.

## Question

Do own-object completions use the exact current own table and canonical original configuration metadata?

## Conclusion

Own completion consumes the retained actual object allocation and current own-table receipt, joins each entry by allocation plus original declaration site/name span, and uses current entry name bytes and visibility independently of canonical body metadata. Private own identities block identical class candidates. Missing canonical metadata or unknown generations withdraws the combined candidate view; class declaration advice retains its separate actual receiver/class prerequisite. No absence, winning MRO, body execution or per-object variable inventory is inferred.

## Scope

Core method completion for independently retained bounded source-created stock objects and closed ordinary own setters. Siblings, opaque names, unknown setters and stale complete source remain distinct. Missing own receipt is not an own-table absence proof.

## Provider answers

### tcl8.4, tcl8.5, tcl8.6, tcl9.0, tcl9.1, jim, bigip

Status: `not-tested`.

This Rust consumer contract has no native execution receipt.

## Consumer bindings

- [rust/tcl-ide-names/src/receiver_identity.rs](../../../../rust/tcl-ide-names/src/receiver_identity.rs), `original_own_method_metadata`: Reborrow one exact own configuration declaration without current dispatch or visibility donation.
- [rust/tcl-ide-names/src/original_oo.rs](../../../../rust/tcl-ide-names/src/original_oo.rs), `own_object_completion_methods`: Consume authentic positioned head and current own-table allocation/generation.
- [rust/tcl-ide-assist/src/completion.rs](../../../../rust/tcl-ide-assist/src/completion.rs), `original_instance_method_candidate_items_at`: Layer exact own identities over separate class declaration candidates.
- Coverage gap. The public completion fixture does not expose the per-object candidates needed to check opaque insertions or isolation after reporting-map erasure. [rust/tcl-ide-assist/src/completion.rs](../../../../rust/tcl-ide-assist/src/completion.rs)
- Coverage gap. The public completion API has no equivalent check for withdrawing candidates after clearing private configuration metadata. [rust/tcl-ide-assist/src/completion.rs](../../../../rust/tcl-ide-assist/src/completion.rs)

## Evidence

- [rust/tcl-ide-names/src/receiver_identity.rs](../../../../rust/tcl-ide-names/src/receiver_identity.rs)
- [rust/tcl-ide-names/src/original_oo.rs](../../../../rust/tcl-ide-names/src/original_oo.rs)
- [rust/tcl-ide-assist/src/completion.rs](../../../../rust/tcl-ide-assist/src/completion.rs)

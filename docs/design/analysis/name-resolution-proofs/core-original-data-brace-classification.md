# naming.core.original-data-brace-classification

Kind: `implementation-contract`

## Problem statement

Variable cursor providers and caller-reference scans can read a variable-shaped substring inside literal data. A nominal command-name role lookup and private delimiter arithmetic neither retain the original effective operand nor distinguish missing ownership from actual source-code applicability.

## Question

How do all variable cursor and lexical caller-reference consumers distinguish original literal data, potential script/expr source and unavailable ownership under one current complete analysis?

## Conclusion

Core offset_in_data_brace_in_analysis accepts the complete retained AnalysisResult and returns Option<bool>. SourceStructure owns original nested regions; native_script_words_in owns whole word extents. The shared original Registry source schema and authentic effective argument origins preserve captured alias prefixes, shadows, case and lambda geometry. Shared expression terms distinguish expression string literals from potential substitution source. None preserves stale, partial, unknown and cooked geometry. Every variable cursor and lexical caller-reference gate consumes this one classification; Scope lookup requires independently enabled lexical declaration advice. Native providers retain their separate original variable naming owners. AuthoredSourceExpressionArguments owns expression ordinal/concatenation grammar. Multiple effective contributors retain unknown until an independently mapped joined original expression is available; no individual contributor is reinterpreted as its own expression or inert data.

## Scope

Original source applicability and lexical compatibility selection only. Conditional source metadata remains conditional. Some(false) does not attest an actual runtime variable substitution, entered frame, handler, complete reference inventory or edit permission. The existing comment classifier is unchanged and has its own narrower source premises.

## Provider answers

### tcl8.4, tcl8.5, tcl8.6, tcl9.0, tcl9.1, jim, bigip

Status: `not-tested`.

No interpreter observation is attached to this Rust source-consumer invariant.

## Consumer bindings

- [rust/tcl-ide-model/src/inert_text.rs](../../../../rust/tcl-ide-model/src/inert_text.rs), `offset_in_data_brace_in_analysis`: Classify source data under actual complete retained ownership and shared word/schema geometry; preserve unavailable outcomes.
- [rust/tcl-ide-model/src/source_structure.rs](../../../../rust/tcl-ide-model/src/source_structure.rs), `SourceStructure::capture`: Own original bracket, Body, case, lambda and declaration source regions without runtime entry or frames.
- [rust/tcl-ide-names/src/variable_queries.rs](../../../../rust/tcl-ide-names/src/variable_queries.rs#L189), `substituting_var_at_position`: Share the actual-analysis cursor classification and positive lexical Scope gate across definition, hover, references, highlights and rename.
- [rust/tcl-ide-names/src/variable_queries.rs](../../../../rust/tcl-ide-names/src/variable_queries.rs#L171), `lookup_var_read_at`: Share the actual-analysis cursor classification and positive lexical Scope gate across definition, hover, references, highlights and rename.
- [rust/tcl-ide-model/src/inert_text.rs](../../../../rust/tcl-ide-model/src/inert_text.rs#L45), `offset_is_inert`: Share the actual-analysis cursor classification and positive lexical Scope gate across definition, hover, references, highlights and rename.
- [rust/tcl-ide-names/src/caller_frame.rs](../../../../rust/tcl-ide-names/src/caller_frame.rs), `substituted_var_read_at`: Delegate cursor and lexical caller-reference classification to the same retained analysis gate; Native callers use independently owned original roots.
- [rust/tcl-ide-names/src/caller_frame.rs](../../../../rust/tcl-ide-names/src/caller_frame.rs), `substituted_read_spans`: Delegate cursor and lexical caller-reference classification to the same retained analysis gate; Native callers use independently owned original roots.
- Implementation reference for original braced data. Direct tri-state classification of plain, nested and Unicode data was removed. [inert_text.rs](../../../../rust/tcl-ide-model/src/inert_text.rs)
- Implementation reference for identifying a script or expression position. Direct classifier assertions over procedure, loop, expression and other selected script fixtures were removed. [inert_text.rs](../../../../rust/tcl-ide-model/src/inert_text.rs)
- Implementation reference for case, lambda and expression classification. The removed private unknown, data and live-position assertions have no direct public replacement. [inert_text.rs](../../../../rust/tcl-ide-model/src/inert_text.rs)
- Implementation reference for alias-captured operand mapping and shadowed heads. The removed private classifier boundary assertions have no direct public replacement. [inert_text.rs](../../../../rust/tcl-ide-model/src/inert_text.rs)
- Implementation reference for entire-source currency and incomplete delimiters. The original direct classifier refusal matrix was removed. [inert_text.rs](../../../../rust/tcl-ide-model/src/inert_text.rs)
- Implementation reference for split and alias-captured expression contributors. The direct private comparison with single original expressions was removed. [inert_text.rs](../../../../rust/tcl-ide-model/src/inert_text.rs)

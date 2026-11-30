# naming.core.original-document-grammar-completion

Kind: `implementation-contract`

## Problem statement

Resolving a document grammar from a profile label can lose the current full lexer configuration, including BOM interpretation, or offer grammar words after the source changes.

## Question

Does closed document-grammar completion preserve the actual current source and every retained parser configuration axis?

## Conclusion

Document-grammar completion consumes the actual Analysis source owner and full lexer configuration before selecting the independently retained closed grammar vocabulary. BOM Skip and Content remain distinct source interpretations; missing or stale original source cannot borrow a nominal profile grammar. This source vocabulary supplies no selected command implementation, runtime lookup, evaluation, Normal or edit authority.

## Scope

Current Core closed document-grammar suggestions, with a genuine Sslic source vocabulary under independently retained BOM Skip/Content and stale-source controls. This is a Rust source-consumer contract; no native-provider or passing Rust receipt is attached.

## Provider answers

### tcl8.4, tcl8.5, tcl8.6, tcl9.0, tcl9.1, jim, bigip

Status: `not-tested`.

This is a Rust source-consumer implementation contract. No native provider observation or executed Rust result is attached; selected source advice supplies no physical native or runtime authority.

## Consumer bindings

- [rust/tcl-lsp-core/src/completion.rs](../../../../rust/tcl-lsp-core/src/completion.rs), `completions`: Select closed document grammar suggestions only after complete current source/configuration correspondence; preserve independently selected parser axes.
- `original_document_grammar_completion_preserves_full_source_configuration` (linked): BOM Skip offers the nested `max-age` keyword and BOM Content offers the root `endpoint` keyword. This fixture keeps the source fixed, so it does not test stale-source refusal. [rust/tcl-lsp-core-it/tests/core_units/completion.rs](../../../../rust/tcl-lsp-core-it/tests/core_units/completion.rs)

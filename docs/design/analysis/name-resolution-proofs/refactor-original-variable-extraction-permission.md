# naming.refactor.original-variable-extraction-permission

Kind: `implementation-contract`

## Problem statement

An inserted scalar assignment needs a fresh destination, the actual selected setter, unobserved store and a valid evaluation/placement change. An available name and scalar spelling prove only part of this: they cannot authorise a new store, move effects or introduce future captures. The actual whole-source analysis and frame must remain independent of reporting labels.

## Question

When may variable extraction edit native Tcl source?

## Conclusion

The five-argument API consumes the actual analysis, complete source/configuration and resolved Registry. Native candidates require an exact static original value word at a genuine SSA point, the independent fresh assignment proposal and scalar source spelling, with complete typed function cells guarding future names. The proposal supplies no store, Normal, motion or edit grant. Extraction edits the source without that proof only when the written program settles each point:

- the assignment goes just before the command that uses the value, in the same script, so a loop body still evaluates it on each pass;
- every word before the value is a literal, so the value moves past nothing that is evaluated;
- no word of the source spells the new variable, which otherwise takes the first unused `name_N`, so no value, trace or alias of it can exist in this file;
- nothing in the source gives a command the name of the stock setter.

Otherwise extraction is disabled with no edits. Core and MCP preserve the disabled reason.

## Scope

Current Native variable extraction interface with stale source, reporting-map removal, prospective collision, shadowed setter and effectful selections. A variable of that name created only by code outside the file is not covered. Lower name/setter proposals remain independent query-only facts.

## Provider answers

### tcl8.4, tcl8.5, tcl8.6, tcl9.0, tcl9.1, jim, bigip

Status: `not-tested`.

This Rust consumer contract has no native execution receipt.

## Consumer bindings

- [rust/tcl-ide-edit/src/refactor/extract_variable.rs](../../../../rust/tcl-ide-edit/src/refactor/extract_variable.rs), `original_assignment_candidate`: Select genuine original word/SSA point and independently retained name/setter proposal.
- [rust/tcl-ide-edit/src/refactor/extract_variable.rs](../../../../rust/tcl-ide-edit/src/refactor/extract_variable.rs), `extract_variable`: Retain full actual analysis and require the written program to settle insertion, store and movement.
- [rust/tcl-mcp/src/tools.rs](../../../../rust/tcl-mcp/src/tools.rs), `extract_variable`: Transport the actual analysis and disabled reason to the tool response.
- The original-source cases return disabled advice without edits when the required extraction permission is missing. [`original_variable_extraction_needs_the_stock_setter_and_a_literal_prefix`](../../../../rust/tcl-lsp-it/tests/core_units/refactor/extraction_availability.rs#L85)
- Implementation reference for complete-word validation and unlicensed extraction advice. Direct assertions on the private word selection have no public replacement. [extract_variable.rs](../../../../rust/tcl-ide-edit/src/refactor/extract_variable.rs)

## Evidence

- [rust/tcl-ide-edit/src/refactor/extract_variable.rs](../../../../rust/tcl-ide-edit/src/refactor/extract_variable.rs)
- [rust/tcl-mcp/src/tools.rs](../../../../rust/tcl-mcp/src/tools.rs)

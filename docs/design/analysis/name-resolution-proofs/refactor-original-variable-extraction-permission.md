# naming.refactor.original-variable-extraction-permission

Kind: `implementation-contract`

## Problem statement

An inserted scalar assignment needs a fresh destination, the actual selected setter, unobserved store and a valid evaluation/placement change. An available name and scalar spelling prove only part of this: they cannot authorise a new store, move effects or introduce future captures. The actual whole-source analysis and frame must remain independent of reporting labels.

## Question

Does variable extraction stop at the independent Native store, motion and insertion boundary after exact naming proposals?

## Conclusion

The five-argument API consumes the actual analysis, complete source/configuration and resolved Registry. Native candidates require an exact static original value word at a genuine SSA point, the independent fresh assignment proposal and scalar source spelling, with complete typed function cells guarding future names. The proposal supplies no store, Normal, motion or edit grant, so Native extraction remains disabled with no edits until those contracts exist. Core and MCP preserve the disabled reason.

## Scope

Current Native variable extraction interface with stale source, reporting-map removal, prospective collision, shadowed setter and effectful selections. No enabled Native extraction is claimed; lower name/setter proposals remain independent query-only facts.

## Provider answers

### tcl8.4, tcl8.5, tcl8.6, tcl9.0, tcl9.1, jim, bigip

Status: `not-tested`.

This Rust consumer contract has no native execution receipt.

## Consumer bindings

- [rust/tcl-lsp-core/src/refactor/extract_variable.rs](../../../../rust/tcl-lsp-core/src/refactor/extract_variable.rs), `original_assignment_candidate`: Select genuine original word/SSA point and independently retained name/setter proposal.
- [rust/tcl-lsp-core/src/refactor/extract_variable.rs](../../../../rust/tcl-lsp-core/src/refactor/extract_variable.rs), `extract_variable`: Retain full actual analysis and stop at missing insertion/store/movement authority.
- [rust/tcl-mcp/src/tools.rs](../../../../rust/tcl-mcp/src/tools.rs), `extract_variable`: Transport the actual analysis and disabled reason to the tool response.
- The original-source cases return disabled advice without edits when the required extraction permission is missing. [`original_variable_extraction_never_promotes_naming_proposals_to_motion_permission`](../../../../rust/tcl-lsp-core-it/tests/core_units/refactor/extraction_availability.rs#L85)
- Implementation reference for complete-word validation and unlicensed extraction advice. Direct assertions on the private word selection have no public replacement. [extract_variable.rs](../../../../rust/tcl-lsp-core/src/refactor/extract_variable.rs)

## Evidence

- [rust/tcl-lsp-core/src/refactor/extract_variable.rs](../../../../rust/tcl-lsp-core/src/refactor/extract_variable.rs)
- [rust/tcl-mcp/src/tools.rs](../../../../rust/tcl-mcp/src/tools.rs)

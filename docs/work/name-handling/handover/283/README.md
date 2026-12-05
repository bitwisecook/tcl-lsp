# Item 283: the split crates' hidden API becomes named API

**[completed]** 5 December 2026. Started from `d660e4861a` (`origin/work`, item 256 completed). The design is [step 11 of the compiler split](../../../../design/compiler/crate-split/11-tcl-native-plan.md) (*Named API*, and *As built* § 283); the parent is [the crate-split design](../../../../design/compiler/crate-split-design.md). Related handovers: [256](../256/README.md), [255](../255/README.md). Items 612 and 630 are not folded in (see *Leftovers*).

Done when (plan): `rg '#\[doc\(hidden\)\]'` over the split crates' `src` finds none outside `test-support` items.

## As built

Commits `e23b7e7d51` and `d9def01f24` (work in progress), `143f1c7993` (the change), `062d1f708c` (`#[must_use]` on newly reachable accessors) and the close-out commit (`git log --grep "item 283"`).

- **Method.** Every `#[doc(hidden)]` item in the ten split crates that had any (199 attributes: `tcl-binding` 113, `tcl-lowering` 23, `tcl-names` 22, `tcl-compiler` 18, `tcl-native-plan` 7, `tcl-values` 6, `tcl-analysis` 4, `tcl-model` 3, `tcl-ir` 2, `tcl-source` 1) was narrowed to `pub(crate)`, then restored to `pub` only where `cargo check --workspace --all-targets` failed, round by round up the crate stack, so each public item has a named user. The resulting public set was then given its module.
- **Outcome.** 149 items are public, named API. 35 are crate-private: 12 modules (`compile_84`, `native_integer_proof`, `formal_topology`, `compiled_preflight`, `ordered_locals`, `compiler_inventory`, `runtime_entry`, `cfg_lower`, `execution_regions`, `source_body_syntax`, `summary_candidates`, `lattice_rebase`), 12 types and functions (`derived_image`, `MayBinding`, `ImportedCommandBinding`, `SourceLookupSnapshot`, `SourceExecutionContext`, `SourceNativeCompilerPolicy`, `SourceOriginalCompilerWords`, `SourceNativeSwitchPreparation`, `ResolvedLowering`, `extract_proved_expr_arg`, `TaintProvenance`, `ObjectFlowEdge`) and 11 fields. 8 attributes marked facade re-exports, now crate-private or deleted; 7 marked `#[cfg(test)]` modules and were dropped. No item was widened.
- **API modules (4).** `tcl_binding::native` (46 names), `tcl_lowering::native` (12), `tcl_analysis::native` (2) and `tcl_native_plan::api` (19). Their contents are listed in the design's *As built*. Consumers (`tcl-lowering`, `tcl-analysis`, `tcl-compiler`, `tcl-native-plan`, `tcl-codegen`, `tcl-compile`, `tcl-ide-edit` and the `-it` crates) name these paths; 115 files changed their paths, by script, then by compiler error.
- **Vocabulary crates without a module.** The hidden items in `tcl-names`, `tcl-values`, `tcl-model`, `tcl-ir` and `tcl-source` were methods on public vocabulary types or free items in already-public, purpose-named modules; they are public where they are. `tcl_model::environment_ingress` no longer re-exports `tcl_registry::model::ingress` (`context_for_profile`, `resolve_environment`, `irules_context`): its callers name the registry seam.
- **Fields.** `SourceCompilerLocalInventory`'s seven fields and `SourceCommandBindings::compiler_invocations` are crate-private behind `#[inline]` getters; `SourceCompilerInvocation`'s fields are crate-private with `source_locals()` and `structured()`. Hidden fields on structs whose other fields are ordinary public fields stay public fields (`FunctionUnit::{source_metadata_input, source_config}`, `FunctionFacts::metadata_context`, `ResolveContext::original_formal_topology`, `lookup_namespace`, `executed_expression`, `SourceNativeStructuredPreparation::{compilation_site, recipe}`).
- **`test-support` items** keep their feature gate and lose the attribute. No feature edge, exception row or `tcl-catalogue` dependency was added.
- **Ratchet.** `crate-layer` now also rejects `#[doc(hidden)]` in the `src` of the twelve split crates (`tcl-source`, `tcl-names`, `tcl-values`, `tcl-model`, `tcl-ir`, `tcl-binding`, `tcl-lowering`, `tcl-analysis`, `tcl-compiler`, `tcl-native-plan`, `tcl-codegen`, `tcl-compile`) unless the attribute stack carries a `test-support` `cfg`: `rust/xtask/src/semantic_ownership/layering/hidden_api.rs`, with one unit test.
- **Docs.** `project-layout.md` names each crate's module; the step-11 design has its state note and *As built*.

## Tests

- Changed (item 499, recorded in the plan): `tcl-codegen-it`'s `ordered_locals::original_native_request_formals_keep_actual_scope_and_withdraw_after_owner_retirement` lost two private-state assertions (the lookup snapshot's formal topology; a clone with its `locals` cleared refusing the expression). The rest of the file reads the inventory through its getters.
- Path and accessor rewrites only, no assertion changed: 51 `tcl-compiler-it` files (`tcl_binding::native`, `tcl_lowering::native`, `tcl_native_plan::api`, the registry ingress seam, the inventory getters, and glob imports narrowed to the names they used), `tcl-binding`'s `command_binding/ir_tests.rs` and `tcl-codegen`'s `wasm/backend/tests.rs` (`git diff --name-only d660e4861a -- 'rust/*-it/*' 'rust/*/src/*tests*'`).
- New: `hidden_api::tests::only_ungated_hidden_items_are_reported` (xtask).
- Deleted: none.

## Evidence

- **Done when.** `rg '#\[doc\(hidden\)\]'` over the twelve split crates' `src` finds 0 (base: 199 in ten crates). `crate-layer` OK, with the new ratchet.
- **Clippy.** `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- **Gates.** `make xtask-gates`: 48 of 50. The two failures were already open at the base: `owner-resolution` (`method_resolution.rs` splits a qualified name by hand, item 639) and `file-sizes` (`tcl-compiler/src/optimiser/elimination.rs`). `value-transfers` needed regenerating for a one-line shift in `definition_values.rs`.
- **xtask tests.** 460 passed, 4 failed, all known: `catalogue_callers` allowlist, two `owner_resolution source_routes_*`, `a_hoisted_test_module_belongs_to_its_parent`. `cargo xtask module-layers`: OK.
- **Split-crate lib tests** pass.
- **`-it` suites** (compared with the item-256 base failure lists):
  - `tcl-compiler-it`: 1,577 failures, identical to the base.
  - `tcl-codegen-it`: 111; one base failure (`inliner_containment`) now passes.
  - `tcl-vm-it`: 42, identical.
  - `tcl-lsp-it`: 1,380, identical.
  - `tcl-lsp-server-it`: 37. One new failure (`navigation_public::opened_workspace_symbols_use_live_text_1854`) passes when run alone, so it is timing-flaky; four base failures pass.
- **Bytecode.** `tcl dis` on 39 corpus files for 8.4, 8.6, 9.0 and 9.1 (156 outputs) is byte-identical to the base.

## Departures from the design

1. **No `native` module for the vocabulary crates or `tcl-ir`.** Their formerly hidden items are methods on public types or free items in public, purpose-named modules; a facade would only duplicate those paths. `tcl-ir`'s design row (`original_source_procedure_bodies` and the rest) was no longer hidden.
2. **No `tcl-unit` `native` module.** `tcl-unit` does not exist yet (item 258). `FunctionUnit::source_metadata_input` and `source_config` stay public fields beside the unit's other public fields; `source_metadata_input()` and `source_lexer_config()` already read them, and tests write them to build foreign inputs.
3. **Getters only where a struct's fields were all hidden.** A hidden field among ordinary public sibling fields stays a public field.
4. **Test-only public items stay public** where a test crate names them as an entry point: `document_realm_bindings_with_resolved_input`, `object_types::{object_handle_classes_full_walk, object_handle_facts_instrumented, LatticeStats}` (the full-walk reference and the cost example) and `api::direct_call_argument_value`.
5. **`SourceCompilerFormalOwner` exposes `OriginalNativeCompilerFormalScope`** as an opaque public type (it was hidden `pub` before), so the inventory's `formals()` can be matched.

## Leftovers

- **Item 612** (`tcl_lowering::api` and the 87 widened lowering items) and **item 630** (`tcl_analysis::api` and the 110 widened analysis items) are not folded in: each narrows items that were never hidden and rewrites every consumer. They start from the `native` modules built here.
- `docs/work/name-handling/ownership/test-cleanup.tsv` still names `rust/tcl-codegen/src/tests/ordered_locals.rs`, a path that moved before this item.

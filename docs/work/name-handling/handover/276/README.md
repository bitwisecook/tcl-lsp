# Item 276: `tcl-model`, part 3 (the result and side-effect records)

**[completed]** 3 December 2026. Started 3 December 2026 from `ba32efad99` (item 275 completed). The design is [step 5](../../../../design/compiler/crate-split/05-tcl-model.md) (§ *276*).

Done when (plan): no back-edge row points into the moved types, their old paths are retired, and the step's measurement record (item 90) is filled.

## Survey at base

| Records | Defined at | What they name |
|---|---|---|
| `StorageType`, `StorageScope`, `ConnectionSide`, `EffectRegion` (with `target_to_region`), `SideEffect`, `CommandSideEffects`, `CalleeSummary` | `side_effects.rs:57-131, 257-310, 475-692` | the compiler's `SideEffectTarget`; `bitflags` |
| `SideEffectTarget` | `side_effects.rs:132-256` | nothing: a copy of the registry core's enum, without `Process` and `ChannelIo`, lifted one-to-one by `lift_registry_target` |
| `ConstantBranch`, `DeadStore`, `ReadBeforeSet`, `UnusedVariable` | `analyses.rs` (the whole module) | nothing |
| `SignatureNamespaceImport{,Source}`, `SignatureNamespaceForget`, `SignatureNamespaceExport`, `SignaturePackagePrefer` | `signature_scan/types.rs` | `tcl_syntax::naming` only |
| `ScopeKind`, `VarDef` | `analyser/types/scopes.rs` | nothing |
| `DefinedSymbol` | `analyser/types/procedures.rs` | `SignatureSourceNameInput` (a binding receipt) |
| `Scope` | `analyser/types/scopes.rs` | `ProcDef`, `ClassDef`, `OriginalLexicalMemberContext`, `OriginalSourceReceiverBodyDeclaration`, `OriginalInterpreterSourceDomain`, the lambda body and readonly dictionary keys, and four crate-private walk fields |
| `SignaturePackageRequire`, `PackageProvide`, `PackageIfneeded` | `signature_scan/types.rs`, `analyser/types/occurrence_records.rs` | `SourcePackageName`, `SignatureSourceNameInput`; `PackageRequireOrigin` and an inherent `impl` over binding |

## As built

- `tcl_model::side_effects`: the records and `target_to_region`, naming the registry core's `SideEffectTarget`. The compiler's copy is deleted; `lift_registry_target` keeps the classifier's reading of the two registry-only targets (`Process` as `Unknown`, `ChannelIo` as `FileIo`). The classification algorithms (`classify_*`, `scope_from_varname`, the storage-scope functions, `storage_type_for_command`) stay in `side_effects.rs` for step 10. `tcl-model` gained `bitflags`.
- `tcl_model::analyses`: `analyses.rs` moved whole; the compiler module is gone.
- `tcl_model::declaration_records`: the namespace import (with its source), forget and export records and `SignaturePackagePrefer`. `SignatureNamespaceImportSource::from_written` and `from_written_with_policy` had no caller and were deleted; `from_written` would have needed `tcl-cmd-core`.
- `tcl_model::scope`: `ScopeKind`, `VarDef` and `DefinedSymbol<R: Receipts>`. `Receipts` gained `NameInput` (`SignatureSourceNameInput`); `analyser::types::DefinedSymbol` is binding's alias.
- No re-exports of the plain records: 87 files name the new paths, and `retired_api_gate` rejects the old `tcl_compiler::` paths of all 20 names (`tcl_compiler::{side_effects, analyses, signature_scan::types, analyser, analyser::types}::…`). `module-layers.tsv` lost its `analyses` row; the regenerated `module-back-edges.tsv` has `registry_invocation → side_effects` at 1 (from 3) and `analyser::types → signature_scan` at 96 (from 101).

### Departures from the design

- `Scope` stays in the analyser. It holds the analyser's lexical and interpreter-source receipts and crate-private walk state (`pub(in analyser)` fields read by the walker); moving it needs a receipt type per field or the walk state split out, which is item 250's body-report work. Its plain parts (`ScopeKind`, `VarDef`, `DefinedSymbol`) moved.
- The package require, provide and ifneeded records stay in binding and the analyser: each holds `SourcePackageName` and `SignatureSourceNameInput` receipts, and `SignaturePackageRequire` has an inherent `impl` over binding types. They move when the receipt trait gains a package-name receipt, with item 250.
- The remaining `registry_invocation → side_effects` reference is the algorithm `normal_handler_effect_regions`, not a record; it goes with step 10's classification move.
- The registry's `Knowledge` (`tcl-registry/src/knowledge.rs`, the completeness of a facts domain) and `tcl-core-types`' `Knowledge` (an answer's certainty) still share a name; item 261 renames the registry's.
- The release-build measurement record is CI-only and was not taken (as for items 248, 249 and 280).

## Item 499

No test moved: the side-effect tests (`side_effects/tests.rs`, `it_5/unit_p12/side_effects/tests.rs`, `it_3/side_effects_binding.rs`) exercise the classifier, which stays, and read the records through their public fields. 28 test files changed only by the path rewrite (20 in `tcl-compiler-it`, 2 in `tcl-lsp-core-it`, 1 in `tcl-codegen-it`, 5 inline compiler test modules); two glob imports (`tcl_compiler::side_effects::*`, `tcl_compiler::analyser::types::*`) gained named `tcl_model` and `tcl_registry` imports. Their item-499 review belongs to item 499's own passes.

## Close-out evidence

- Done when: no back-edge row points into the moved records (the one `registry_invocation → side_effects` reference is an algorithm); every old path is retired; the measurement record is not taken (above).
- Workspace clippy `--all-targets -D warnings`: clean.
- `make xtask-gates`: 48 of 50 (`registry-axes`, item 558; `file-sizes`, `tcl-cmd-core/src/clock.rs`; both at base). `check-host-lockfiles` passes after refreshing the eight host lockfiles for `bitflags`.
- The `-it` failure-set comparison is run once after item 277 (see that item).

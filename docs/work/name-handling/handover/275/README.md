# Item 275: `tcl-model`, part 2 (the analysis inputs, `ProcDef` and `ClassDef`)

**[completed]** 3 December 2026. Started 3 December 2026 from `a5a21037d0` (item 249 completed). The design is [step 5](../../../../design/compiler/crate-split/05-tcl-model.md) (§ *275*).

Done when (plan): no back-edge row points into the moved types, and their old paths are retired.

## Survey at base

| Type | Defined at | What it names in the compiler |
|---|---|---|
| `ResolvedAnalysisInput` | `analyser/input.rs` (292) | `command_binding::TrustedSourceModuleLoader`; four `pub(super)` fields the analyser reads directly; `for_nested_source`, `same_by_generation`, `hash_by_generation`, `same_context_generation` are `pub(crate)` |
| `EntryProcedureFrame` | `analyser/input/entry_frame.rs` (67) | nothing |
| `TrustedSourceModuleLoader` | `command_binding/trusted_packages.rs:86` | nothing (`tcl-names`, `tcl-dialect`, `tcl-lexer`, `tcl-native-model`) |
| `OriginalAnalyserSourceSettings` | `analyser/source_settings.rs` | `Analyser`'s private fields (`capture`, `apply`); `ClassFactoryIndex` and `SubclassProvidedMethods` (`analyser/types/class_factories.rs`, which names only `tcl_lexer::Token`); `source_graph::current_analysis` in the `AnalysisResult` impl |
| `ProcDef` | `analyser/types/procedures.rs:243` | `SignatureSourceCommand` (whose constructors name binding's publication and lookup types), `ParamDef`, `SourceFormalCount` (which holds `Arc<SignatureSourceFormalParameters>`, whose methods name `command_binding::formal_topology` and `registry_invocation`) |
| `ClassDef` | `analyser/types/class_def.rs:157` (834) | four ledgers (`OriginalSourceMemberLedger` 1,187 lines naming `command_binding`, `registry_invocation`, `AnalysisResult`; property, relation and special-member ledgers), `class_members` (`MethodDef`, `PropertyDef`, naming `ir::MethodKind`, `class_hierarchy`, `item_tree`), `SignatureSourceCommand`, `SignatureSourceLookup` |

References: `ResolvedAnalysisInput` 1,100 path mentions (552 `tcl_compiler::analyser::`, 517 `crate::analyser::`), 94 grouped imports; `TrustedSourceModuleLoader` 15; `OriginalAnalyserSourceSettings` 27; `EntryProcedureFrame` 5.

### The design and the tree

The design treats `ProcDef` and `ClassDef` as records with two receipt fields (`NameInput`, `Lookup`). At base `ProcDef` has no `original_name_input` field; its binding-tied fields are `source_name: SignatureSourceCommand` and `formal_count: SourceFormalCount`, both listed by the design as receipt-free, but both have inherent methods over binding types, so they cannot move without those methods. `ClassDef` carries four ledgers and the member records, which name binding, `registry_invocation` and `AnalysisResult`. One receipt trait with two associated types does not cover them.

## Work packages

| Package | What | State |
|---|---|---|
| P0 | This survey | done |
| P1 | The inputs: `ResolvedAnalysisInput`, `EntryProcedureFrame`, `TrustedSourceModuleLoader` and `OriginalAnalyserSourceSettings` (with `class_factories`) to `tcl_model::input`; `capture`/`apply` and the `source_graph` call stay in the compiler; rewrite every path, no re-exports | done |
| P2 | `Receipts` and `ProcDef<R>` with the receipt-free records | done |
| P3 | `ClassDef<R>` with the member records | done |
| P4 | Ledgers and gates; close-out | done |

## As built

- `tcl_model::input`: `ResolvedAnalysisInput` (fields private; the analyser reads its accessors, plus a new `shared_entry_procedure_frame`; `for_nested_source`, `same_by_generation`, `hash_by_generation` and `same_context_generation` are public, as the compiler calls them), `EntryProcedureFrame`, `TrustedSourceModuleLoader`, `OriginalAnalyserSourceSettings` and `AnalysisDepth`. The settings' fields are public: `capture` and `apply` read the analyser's private state, so they stay in the compiler as functions (`analyser::source_settings::{capture, apply}`), with the `source_graph::current_analysis` check.
- `tcl_model::class_factories`: the whole `analyser/types/class_factories.rs` (the settings name `ClassFactoryIndex` and `SubclassProvidedMethods`).
- `tcl_model::procedure`: `ParamDef`, `SourceFormalCountOrigin`, `SourceFormalCountProjection` (with `new` and `unknown`), `ProcArgTrait`, `ScriptParameter{,Frame,Timing}` and `ProcDef<R: Receipts>`.
- `tcl_model::receipts`: `Receipts` with associated types `Command` (`SignatureSourceCommand`) and `FormalCount` (`SourceFormalCount`), and the two read traits `SourceCommandReceipt` (`source_spelling`) and `FormalCountReceipt` (`projection`). Binding's `signature_scan::receipts::BindingReceipts` implements it; `analyser::ProcDef` is the alias `tcl_model::procedure::ProcDef<BindingReceipts>`, so its path and every struct literal are unchanged. `SourceFormalCountProjection::from_logical_formals` became the compiler function `signature_scan::formal_count::logical_formals_projection`.
- No re-exports. `retired_api_gate` rejects the old `tcl_compiler::` paths of every moved name; `module-layers.tsv` lost the `analyser::input` row and `module-back-edges.tsv` its `analyser::input → command_binding` edge; `deny.toml`'s `tcl-model` layer lists its 25 dependants and `tcl-names` gained `tcl-model`; the owner-resolution manifest and the `DeclaredSurface` one-oracle owners name the new files.
- `tcl_model::class_def`: `ClassDef<R: ClassReceipts>` with its merge (`absorb_declarations`, now public: the analyser's handlers call it), `MetaclassProvenance`, `SourceNameAmbiguity` and `ClassCommandFallback`. `tcl_model::class_members`: `MethodDef<R: Receipts>`, `ObjectMethodDef<R>`, `PropertyDef`, `MemberSide` (its table accessors generic over `ClassDef<R>`), `DefinitionAbort{,Kind}`, `MemberRetractionRecord`, `RenamedMember` and the four member-key functions.
- `Receipts` gained `Lookup` (`SignatureSourceLookup`), and the supertraits `Clone + Debug + PartialEq + Eq`, so the generic records' derives hold. A sub-trait `ClassReceipts: Receipts` names the four source ledgers (`MemberLedger`, `SpecialMemberLedger`, `PropertyLedger`, `RelationLedger`), each bounded by `ClassLedger` (`Default + Clone + Debug + Eq` and `absorb(&mut self, &Self, other_ran_second)`). The ledgers stay in the analyser; their `absorb` became the `ClassLedger` impl. `BindingReceipts` implements both traits (`signature_scan::receipts`).
- Stay in the compiler: `ObjectMemberState` (it holds `LogicalSourceObjectMemberState`), `OriginalCountedBodyMethod` and `OriginalCountedClass` (they hold a `registry_invocation` body). The aliases `ProcDef`, `ClassDef`, `MethodDef` and `ObjectMethodDef` are in `analyser::types`, which `module-layers.tsv` ranks with `tcl-model`, so binding's references through them are not back-edges; at `signature_scan::receipts` they made `ir → signature_scan` one.
- No re-exports of the plain records: 90 files name `tcl_model::class_def` or `tcl_model::class_members`, and `retired_api_gate` rejects `tcl_compiler::analyser::{,types::}` for each of the 13 names.

### Departures from the design

- The receipt trait carries `Command` and `FormalCount`, not `NameInput` and `Lookup`: at base `ProcDef` holds no `SignatureSourceNameInput`, and `SignatureSourceCommand` and `SourceFormalCount` (which the design lists as receipt-free) have inherent methods over binding types (`command_binding::formal_topology`, `registry_invocation`), so they stay in binding as receipts. `Lookup` arrived with `ClassDef`; `NameInput` arrives with 276's `DefinedSymbol`.
- `ClassDef` takes a sub-trait, `ClassReceipts`, for its four source ledgers; the ledgers are the analyser's records, which `ProcDef` and `MethodDef` have no use for, so they stay off `Receipts`.
- `Receipts` requires `Clone + Debug + PartialEq + Eq` of the marker type.
- `OriginalAnalyserSourceSettings` has public fields in place of an opaque type with `capture`/`apply`.
- `module-layers.tsv` still maps `signature_scan::scope::SignatureSourceCommand` to `tcl-model`; it stays in binding as a receipt, and the row goes with step 8's binding rows.

## Item 499

P1 and P2 moved or rewrote no test. P3 moved six `analyser/types/tests.rs` tests (`class_member_key_disambiguates_method_and_classmethod`, `class_def_default_has_oo_class_metaclass` and the four `absorb_declarations_*`) to `rust/tcl-model/src/class_def/tests.rs`. They read only public fields and the public merge, so they moved unchanged apart from a test `Receipts` implementation with empty ledgers; the partition rows say so. 294 test files across 13 crates changed only by the mechanical path rewrite in P1 and P2 (188 in `tcl-compiler-it`, 76 in `tcl-lsp-core-it`; the list is `git diff --name-only a5a21037d0 4d83e67971` filtered to test paths), and 23 more in P3 (16 in `tcl-compiler-it`, 5 in `tcl-lsp-core-it`, 2 inline compiler test modules); two `tcl-compiler-it` glob imports of `analyser::types::*` became named `tcl_model` imports. Their item-499 review belongs to item 499's own passes.

## Close-out evidence

- Done when: `module-back-edges.tsv` has no row into the moved types (the regenerated ledger dropped `command_binding → analyser` from 18 to 12, and `compilation_unit → analyser`, `lowering → analyser` and `realm → analyser`, which were references to the moved class records; `analyser::types → signature_scan` fell from 110 to 101); `retired_api_gate` rejects every old path.
- `cargo test -p tcl-model`: 15 pass (9 lattice, 6 class record).
- Workspace clippy `--all-targets -D warnings`: clean.
- `make xtask-gates`: 48 of 50 (`registry-axes`, item 558; `file-sizes`, `tcl-cmd-core/src/clock.rs`; both at base).
- The `-it` failure-set comparison is run once after item 277 (see that item).

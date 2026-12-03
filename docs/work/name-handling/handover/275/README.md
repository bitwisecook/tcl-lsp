# Item 275: `tcl-model`, part 2 (the analysis inputs, `ProcDef` and `ClassDef`)

**[in progress]** Started 3 December 2026 from `a5a21037d0` (item 249 completed). The design is [step 5](../../../../design/compiler/crate-split/05-tcl-model.md) (§ *275*).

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
| P3 | `ClassDef<R>` | not started |
| P4 | Ledgers and gates; close-out | P1 and P2's ledgers done; close-out waits for P3 |

## As built so far (P1, P2)

- `tcl_model::input`: `ResolvedAnalysisInput` (fields private; the analyser reads its accessors, plus a new `shared_entry_procedure_frame`; `for_nested_source`, `same_by_generation`, `hash_by_generation` and `same_context_generation` are public, as the compiler calls them), `EntryProcedureFrame`, `TrustedSourceModuleLoader`, `OriginalAnalyserSourceSettings` and `AnalysisDepth`. The settings' fields are public: `capture` and `apply` read the analyser's private state, so they stay in the compiler as functions (`analyser::source_settings::{capture, apply}`), with the `source_graph::current_analysis` check.
- `tcl_model::class_factories`: the whole `analyser/types/class_factories.rs` (the settings name `ClassFactoryIndex` and `SubclassProvidedMethods`).
- `tcl_model::procedure`: `ParamDef`, `SourceFormalCountOrigin`, `SourceFormalCountProjection` (with `new` and `unknown`), `ProcArgTrait`, `ScriptParameter{,Frame,Timing}` and `ProcDef<R: Receipts>`.
- `tcl_model::receipts`: `Receipts` with associated types `Command` (`SignatureSourceCommand`) and `FormalCount` (`SourceFormalCount`), and the two read traits `SourceCommandReceipt` (`source_spelling`) and `FormalCountReceipt` (`projection`). Binding's `signature_scan::receipts::BindingReceipts` implements it; `analyser::ProcDef` is the alias `tcl_model::procedure::ProcDef<BindingReceipts>`, so its path and every struct literal are unchanged. `SourceFormalCountProjection::from_logical_formals` became the compiler function `signature_scan::formal_count::logical_formals_projection`.
- No re-exports. `retired_api_gate` rejects the old `tcl_compiler::` paths of every moved name; `module-layers.tsv` lost the `analyser::input` row and `module-back-edges.tsv` its `analyser::input → command_binding` edge; `deny.toml`'s `tcl-model` layer lists its 25 dependants and `tcl-names` gained `tcl-model`; the owner-resolution manifest and the `DeclaredSurface` one-oracle owners name the new files.

### Departures from the design

- The receipt trait carries `Command` and `FormalCount`, not `NameInput` and `Lookup`: at base `ProcDef` holds no `SignatureSourceNameInput`, and `SignatureSourceCommand` and `SourceFormalCount` (which the design lists as receipt-free) have inherent methods over binding types (`command_binding::formal_topology`, `registry_invocation`), so they stay in binding as receipts. `NameInput` and `Lookup` arrive with the records that hold them (`ClassDef`'s `metaclass_lookup`, 276's `DefinedSymbol`).
- `OriginalAnalyserSourceSettings` has public fields in place of an opaque type with `capture`/`apply`.

## Where P3 stands (`ClassDef<R>`)

Not started. What it needs, from the survey:

- `ClassDef`'s binding-tied fields: `source_name` (`R::Command`), `metaclass_lookup` and `relation_lookups` (`SignatureSourceLookup`, a new `R::Lookup`), and the four ledgers `original_members`, `original_special_members`, `original_properties`, `original_relations` (1,915 lines, naming `command_binding`, `registry_invocation`, `AnalysisResult` and `ResolvedAnalysisInput`). `ClassDef`'s own methods (`class_def.rs:458-759`) touch the ledgers only through `absorb(&other, other_ran_second)`, so each ledger can be an associated type bounded by one `Absorb` trait plus `Default + Clone + Debug + PartialEq + Eq`.
- The member records in `class_members.rs`: `PropertyDef`, `MemberSide`, `MemberRetractionRecord`, `RenamedMember`, `DefinitionAbort{,Kind}` look plain and can move; `MethodDef` holds `SourceFormalCount` (so `MethodDef<R>`) and its `impl` (`class_members.rs:86-180`) names `class_hierarchy`, `item_tree` and `ir::MethodKind`, which must become compiler functions or a trait; `ObjectMemberState` names `LogicalSourceObjectMemberState` and stays.
- `MetaclassProvenance`, `SourceNameAmbiguity`, `ClassCommandFallback`, `OriginalCountedBodyMethod`, `OriginalCountedClass` (`class_def.rs:39-155`) need checking for binding edges.
- Then the alias `analyser::ClassDef = tcl_model::class_def::ClassDef<BindingReceipts>`, the retired paths, the module-layers rows (`analyser::types` split) and the item's close-out (done-when: no back-edge row into the moved types).

## Item 499

No test moved or was rewritten in P1 or P2: `tcl-model` has no new tests, and the moved types had none inline. 294 test files across 13 crates changed only by the mechanical path rewrite (`tcl_compiler::analyser::ResolvedAnalysisInput` and the other moved names to `tcl_model::`), 188 of them in `tcl-compiler-it` and 76 in `tcl-lsp-core-it`. Their item-499 review (private-state assertions rewritten or deleted with a record) was not done here: it is larger than this step and belongs to item 499's own passes over those crates. The list is `git diff --name-only a5a21037d0 4d83e67971` filtered to test paths.

## Checks at the stopping point (`4d83e67971`)

- Workspace clippy `--all-targets -D warnings`: clean.
- `make xtask-gates`: 48 of 50 (`registry-axes`, item 558; `file-sizes`, `tcl-cmd-core/src/clock.rs`; both at base).
- Failure sets by test name (`RUST_MIN_STACK=67108864`, `TCL_LIBRARY` unset, jimsh oracle set), equal to the comparison runs: `tcl-compiler-it` 1,577 (= item 280's HEAD), `tcl-codegen-it` 108 (= 280), `tcl-vm-it` 59 (= 280), `tcl-lsp-core-it` 1,365 (= `4cf36ac016`). Nothing fails only here.

## Next

1. P3: `ClassDef<R>` as above.
2. P4: close-out (done-when: no back-edge row into the moved types, old paths retired), then items 276 and 277.

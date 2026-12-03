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
| P2 | `Receipts` and `ProcDef<R>` with the receipt-free records | |
| P3 | `ClassDef<R>` | |
| P4 | Ledgers and gates; close-out | |

# 289: split tcl-lsp-core into feature crates

Status: designed 26 November 2026. Plan item 289, with item 270 (its tests'
dependencies). Builds on [288](288-spectcl-edge.md) (the source store and the
notice types leave first) and on item 90's step 5 (`tcl-model`). [290](290-lsp-server.md)
builds on it, and so do [293](293-mcp.md) and [295](295-hub-crates.md).

## Problem

`tcl-lsp-core` is 245k lines in `src`: 132k production and 113k in test files
and `#[cfg(test)]` modules, plus 33k in `tests/` (a brace-matching scan, 26
November 2026). It has 80 top-level modules, and 49 of them form one
strongly connected graph of `crate::` references (Tarjan over production
code). An edit to any feature rebuilds all of it and its 10 direct
dependents: `tcl-lsp-db`, `tcl-lsp-server`, `tcl-mcp`, `tcl-cli`,
`tcl-cli-support`, `f5-cli`, `f5-xc`, `tcl-spec-studio`, `xtask` and, until
288, `tcl-spectcl`.

Most consumers want a sliver (`rg tcl_lsp_core::`, production code):

| Consumer | Modules it names |
|---|---|
| `f5-xc` | `diagnostic_policy` (1 use) |
| `f5-cli` | `formatting`, `minify`, `file_uri`, `profile_for_dialect` |
| `bigip-query-wasm` | `formatting` |
| `tcl-spec-studio` | `formatting`, `procedure_symbol`, `optional_profile_for_dialect` |
| `tcl-cli-support` | `source_decode`, `SourceSyntaxStructure`, `context_for_dialect_profile` |
| `xtask` | `semantic_tokens`, `file_uri`, `source_style`, `source_decode`, profile helpers |
| `tcl-lsp-db` | `semantic_tokens`, `folding`, `document_symbols`, `workspace_index`, `source_graph`, `diagnostic_policy`, profile helpers (item 286 removes the edge) |
| `tcl-mcp` | 21 modules, led by `refactor` (20), `diagnostic_policy` (10), `formatting`, `graphs`, `document_symbols` |
| `tcl-lsp-server` | 40 modules |

It also links three domain crates in its normal dependencies:

| Domain crate | Where `tcl-lsp-core` names it |
|---|---|
| `tcl-bigip` (52k prod) | `bigip.rs` (parser, rule extraction), `semantic_tokens/config_documents.rs` (BIG-IP and APL tokens), `diagnostic_policy.rs:39,340` (`ConfigDiagnostic` → `Finding`), `code_actions.rs:653` (partition rename) |
| `tcl-irules` (3k prod) | `ilx_navigation.rs`, `irules_object_refs.rs` (a re-export), `semantic_tokens/irules_document.rs`, `semantic_tokens/original.rs:1117` (object operands) |
| `tcl-sslictcl` (8k prod) | `sslictcl_diagnostics.rs` |

So every consumer, whatever sliver it wants, builds all of `tcl-lsp-core` and
the three domain crates beneath it:

```mermaid
flowchart LR
  f5xc["f5-xc"]
  f5Cli["f5-cli"]
  studio["tcl-spec-studio"]
  cliSupport["tcl-cli-support"]
  xtask["xtask"]
  lspDb["tcl-lsp-db"]
  tclMcp["tcl-mcp"]
  tclCli["tcl-cli"]
  lspServer["tcl-lsp-server"]
  spectcl["tcl-spectcl (until 288)"]
  lspCore["tcl-lsp-core, 132k prod"]
  bigip["tcl-bigip"]
  irules["tcl-irules"]
  sslictcl["tcl-sslictcl"]
  f5xc --> lspCore
  f5Cli --> lspCore
  studio --> lspCore
  cliSupport --> lspCore
  xtask --> lspCore
  lspDb --> lspCore
  tclMcp --> lspCore
  tclCli --> lspCore
  lspServer --> lspCore
  spectcl --> lspCore
  lspCore --> bigip
  lspCore --> irules
  lspCore --> sslictcl
```

Its dev-dependencies cascade: `tcl-spectcl` (one test,
`completion/inherited_registry_roster_completion_tests.rs:43`,
`core_surfaces::ensure`) and `tcl-codegen` (one test,
`tests/it_5/issue_2507.rs:84,295`, `codegen::helpers::tcl_list_element`, a
re-export of `tcl_native_plan::codegen_helpers`). Its two test features,
`truth-table` and `transport-fixtures`, are enabled by the dev-dependencies
of `tcl-cli`, `tcl-lsp-server` and `tcl-mcp`, so a worktree that builds and
tests the server compiles `tcl-lsp-core` and its dependents twice.

Seventeen modules run the analyser themselves (86 `Analyser::new` /
`.analyse(` sites in production code: `semantic_tokens`, `formatting`,
`minify`, `workspace_index`, `refactor`, `graphs`, `tk_preview` and ten more),
rather than taking an `AnalysisResult` from their caller.

## Design

### The groups

The groups come from the module graph. A rank is assigned to each group, and
the production `crate::` references from a lower or equal rank to a higher
one are counted. With the assignment below they total 86 references over 47
module pairs; the next section lists how each kind is cleared. Sizes are
production lines.

| Crate | Rank | Modules | Prod | Test |
|---|---|---|---|---|
| `tcl-source-store` (288) | — | `vfs`, `file_uri`, `source_decode`'s decoder | 2.5k | 1.5k |
| `tcl-ide-model` | 1 | positions (`LspRange`, `byte_offset_at`, `span_to_range`, `utf16_*` out of `definition`), `source_structure`, `original_context`, `original_invocation`, `executable_regions`, `expr_context`, `inert_text`, `document_floor`, `pattern_components`, `format_template`, `wire_session`; the plug-in traits | 5.5k | 3.1k |
| `tcl-ide-names` | 2 | `definition`'s resolution half (`CallResolution`, `resolve_*`, `lookup_var_*`), `original_declaration`, `original_indexed_location`, `original_name_edit`, `original_oo`, `oo_body`, `oo_dispatch`, `receiver_identity`, `registered_instance`, `caller_frame`, `method_symbol`, `variable_symbol`, `namespace_symbol`, `procedure_symbol`, `math_function_symbol`, `vendor_declaration`, `namespace_import`, `original_source_views`, `declaration_outline`; `refactor::FrameWalk` | 19.4k | 15.4k |
| `tcl-ide-diagnostics` | 3 | `diagnostic_policy`, `diagnostic_subject`, `diagnostic_report`, `check_payload`, `source_style` with the W107/W109 renderer | 6.1k | 4.7k |
| `tcl-ide-workspace` | 3 | `workspace_index`, `package_resolver`, `source_graph`, `config_ini`, `tcl_install`, `workspace_symbols` | 20.3k | 16.6k |
| `tcl-ide-symbols` | 4 | `document_symbols`, `folding`, `selection_range` | 3.2k | 3.5k |
| `tcl-ide-format` | 4 | `formatting`, `minify` | 10.9k | 7.3k |
| `tcl-ide-nav` | 5 | the goto half of `definition`, `declaration`, `implementation`, `type_definition`, `type_hierarchy`, `call_hierarchy`, `original_call_hierarchy`, `references`, `document_links`, `code_lens`, `linked_editing_range` | 13.6k | 14k |
| `tcl-ide-assist` | 5 | `completion`, `snippets`, `signature_help`, `hover`, `inlay_hints`, `irules_context` | 12.8k | 16k |
| `tcl-ide-tokens` | 5 | `semantic_tokens` less its two domain files | 8.5k | 8.5k |
| `tcl-ide-views` | 5 | `graphs`, `tk_preview` | 3.5k | 1.3k |
| `tcl-ide-edit` | 6 | `refactor` (less `FrameWalk`), `code_actions`, `rename`, `rename_safety`, `namespace_rename`, `original_command_rename`, `original_member_rename`, `file_ops` | 23.4k | 19.4k |
| `tcl-ide-f5` (adapter) | 7 | `bigip`, `ilx_navigation`, `irules_object_refs`, `semantic_tokens/config_documents.rs`, `semantic_tokens/irules_document.rs`, the `ConfigDiagnostic` conversion, the partition-rename action | 2.6k | 1k |
| `tcl-ide-sslictcl` (adapter, interim) | 7 | `sslictcl_diagnostics`, until item 457 | 0.1k | 0.1k |

The ranks as a graph. An arrow means "may depend on": each group may name the
groups below it, never one beside it. The adapters are the only crates that
see both the traits and the domain crates; the fixtures crate sits above the
crate it serves.

```mermaid
flowchart TB
  subgraph r7["rank 7: adapters"]
    ideF5["tcl-ide-f5"]
    ideSsl["tcl-ide-sslictcl"]
  end
  fixtures["tcl-ide-diagnostics-fixtures (dev-only)"]
  subgraph r6["rank 6"]
    edit["tcl-ide-edit"]
  end
  subgraph r5["rank 5"]
    nav["tcl-ide-nav"]
    assist["tcl-ide-assist"]
    tokens["tcl-ide-tokens"]
    views["tcl-ide-views"]
  end
  subgraph r4["rank 4"]
    symbols["tcl-ide-symbols"]
    format["tcl-ide-format"]
  end
  subgraph r3["rank 3"]
    diagnostics["tcl-ide-diagnostics"]
    workspace["tcl-ide-workspace"]
  end
  subgraph r2["rank 2"]
    names["tcl-ide-names"]
  end
  subgraph r1["rank 1"]
    model["tcl-ide-model"]
  end
  store["tcl-source-store (288)"]
  subgraph domain["domain crates"]
    bigip["tcl-bigip"]
    irules["tcl-irules"]
    sslictcl["tcl-sslictcl"]
  end
  r6 --> r5
  r5 --> r4
  r4 --> r3
  r3 --> r2
  r2 --> r1
  r1 --> store
  fixtures --> diagnostics
  ideF5 -->|"implements traits"| r5
  ideF5 -->|"FindingSource"| diagnostics
  ideF5 -->|"ActionContributor"| edit
  ideF5 --> bigip
  ideF5 --> irules
  ideSsl -->|"FindingSource"| diagnostics
  ideSsl --> sslictcl
```

The prefix is `tcl-ide-`, not `tcl-lsp-`: these crates are protocol-neutral
(no `ls-types` or `tower` dependency today), and the CLI, MCP and the spec
studio use them as much as the server does. `tcl-lsp-*` is kept for the
server stack in 290.

`lib.rs`'s profile helpers (`environment_for_dialect`, `profile_for_dialect`,
`registry_for_dialect`, `context_for_dialect_profile` and six more,
`lib.rs:167–338`) select surfaces by name. That is an entry point's job
(registry split rule), so they move to `tcl-catalogue` (item 264), as item
286 already expects. The ten feature-internal calls
(`crate::profile_for_dialect`) become a profile in the feature's input.

### Clearing the back-edges

| Kind | References | Fix |
|---|---|---|
| names → `hover` (`original_source_views`, `method_symbol`, `definition`) | 12 | the hover rendering they call (`hover::hover` for documentation regions) moves to `tcl-ide-names` as `source_documentation`; `tcl-ide-assist` keeps the request |
| names → `workspace_index`, `source_graph`, `package_resolver` | 14 | the index's data types (`WorkspaceIndex`, `MethodAccess`, `RunOrder`, `RunEdge`, `RunEdgeKind`) move to `tcl-ide-names`; the builders stay in `tcl-ide-workspace` |
| names → `references`, `call_hierarchy`, `type_hierarchy`, `code_lens` | 16 | `MAX_DISPATCH_SCAN_DEPTH`, `dispatch_source_context` and the three `original_declaration` lens helpers move down with their one caller |
| nav, model, names, tokens → `refactor` | 17 | `FrameWalk` (32 uses in all), `RefactorEdit` and `source_rewrite` move to `tcl-ide-names` |
| names, format, nav → the rename modules | 7 | `rename::TextEdit` moves to `tcl-ide-model`; `OriginalLinkedSourceSpelling` to `tcl-ide-names` |
| model and store → names and nav | 7 | `source_structure` and `expr_context` use position helpers, which move to `tcl-ide-model`; `executable_regions` → `oo_body` (1) moves down with its helper |
| tokens, assist → domain | 3 | become plug-in calls (below) |
| the rest | 10 | one or two references each (`minify` and `graphs` → `references`, `workspace_index` → `call_hierarchy`); each helper moves to the lower side |

Equal ranks do not name each other, so `tcl-ide-diagnostics` and
`tcl-ide-workspace` (rank 3) lose their two references to each other
(`diagnostic_policy` → `config_ini`): the config layer's policy section moves
into `tcl-ide-diagnostics`.

### What each crate depends on

Each crate names only the compiler crates its modules use today
(`tcl_compiler::X` references per group, mapped through CSD's table):

| Crate | Compiler crates |
|---|---|
| `tcl-ide-model` | `tcl-source`, `tcl-model`, `tcl-binding` (`original_invocation`'s registry words), `tcl-ir` |
| `tcl-ide-names` | `tcl-source`, `tcl-names`, `tcl-model`, `tcl-binding`, `tcl-ir` |
| `tcl-ide-diagnostics` | `tcl-model` (`DocumentFacts`, the findings and rewrite findings in it); interim, until `DocumentFacts` exists: `tcl-diagnostics` (the code catalogue and `run_all_checks`' result types) and `tcl-optimiser` (rewrite findings), as exception rows |
| `tcl-ide-workspace` | `tcl-binding`, `tcl-model`, the unit crate (`auto_path_eval`, `compilation_unit`: 30 uses) |
| `tcl-ide-format` | `tcl-binding`, `tcl-model`, `tcl-lowering` (`minify`), `tcl-ir`, `tcl-analysis` (3), `tcl-optimiser` (1) |
| `tcl-ide-nav`, `tcl-ide-assist`, `tcl-ide-edit` | `tcl-binding`, `tcl-model`, `tcl-source`, `tcl-ir`, the unit crate; `tcl-lowering` for `assist` and `edit` |
| `tcl-ide-tokens`, `tcl-ide-symbols` | `tcl-binding`, `tcl-model`, `tcl-source`, `tcl-ir` |
| `tcl-ide-views` | `tcl-analysis`, `tcl-lowering`, `tcl-ir`, the unit crate |

No feature crate depends on `tcl-diagnostics` to run analyses. The 86
analyser calls, and `minify`'s optimiser run (`minify.rs:324`), become the
input's `document: &dyn DocumentFacts`. `DocumentFacts` is the binding-free
record in `tcl-model` that `AnalysisResult` projects into, and `tcl-semantic`
implements it (coordinator decision D-C). The server gets it from
`tcl-lsp-session`, the CLI and MCP from `tcl-db`'s batch constructor; no
feature crate names `tcl-db`. `AnalysisResult` itself stays in
`tcl-diagnostics` (05-tcl-model:390), so the target edge from a feature crate
is to `tcl-model` only. Seven compiler modules
the groups name are not in CSD's table (`lambda_literal` 20 uses,
`object_types`, `value_shapes`, `types`, `def_use`, `dataflow_graph`,
`taint_interproc`); item 247's ledger places them.

### Domain crates plug in

Each feature crate that takes a contribution defines its trait beside its
entry point, and takes the set as an argument. Sketches:

```rust
// tcl-ide-model (target, decision D-C)
pub struct DocumentInput<'a> {
    pub text: &'a str,
    pub environment: &'a DocumentEnvironment,
    pub facts: FactView<'a>,                 // tcl_registry: the generation and the document's entry selection (item 480)
    pub context: &'a ContextIntervals,       // tcl_binding: the facet selection per interval (308)
    pub document: &'a dyn DocumentFacts,     // tcl_model: what the analysis found
}
pub trait DocumentKind: Send + Sync {
    fn id(&self) -> &'static str;             // "bigip-conf", "apl", "sslictcl"
    fn claims(&self, input: &DocumentInput<'_>) -> bool;
}
// tcl-ide-tokens
pub trait TokenContributor: Send + Sync {
    fn document_tokens(&self, input: &DocumentInput<'_>) -> Option<Vec<RawToken>>;
    fn object_operands(&self, input: &DocumentInput<'_>) -> Vec<OperandToken>;
}
pub fn semantic_tokens(input: &DocumentInput<'_>, plugins: &[&dyn TokenContributor]) -> Vec<RawToken>;
// tcl-ide-diagnostics
pub trait FindingSource: Send + Sync {
    fn findings(&self, input: &DocumentInput<'_>) -> Vec<Finding>;
}
// tcl-ide-nav and tcl-ide-edit: NavigationContributor (ILX method calls),
// ActionContributor (BIG-IP stanza actions)
```

Hover, completion and signature help read the facet at a position as
`input.context.at(offset)` over `input.facts`, the same selection binding and
the diagnostics used, so the two cannot disagree on a versioned fact. Rules
and layout hooks reach the registry through `input.facts.hooks()`.

During the extraction (289's own work list) the input carries what the
caller has today: `analysis: Option<&AnalysisResult>` and
`registry: &CommandRegistry`. The three fields above replace them after
`tcl-semantic`, item 480's `FactView` and 308a's intervals exist, without
moving a crate again. The extraction waits for none of them (owner priority,
26 November 2026).

A semantic-token request then runs like this. The caller supplies the
analysis; the feature crate never runs the analyser, and it learns about
BIG-IP only through the contributor it is handed:

```mermaid
sequenceDiagram
  participant Entry as Entry point (server session, CLI, MCP)
  participant Db as tcl-db
  participant Tokens as tcl-ide-tokens
  participant F5 as tcl-ide-f5
  participant Bigip as tcl-bigip
  Entry->>Db: analysis for the document (session query, or the batch constructor)
  Db-->>Entry: DocumentFacts, ContextIntervals and the generation
  Entry->>Tokens: semantic_tokens(input, [tcl-ide-f5])
  Tokens->>F5: document_tokens(input)
  F5->>F5: DocumentKind claims "bigip-conf"?
  alt a BIG-IP or APL document
    F5->>Bigip: parse and extract
    Bigip-->>F5: config model
    F5-->>Tokens: Some(tokens)
  else a Tcl or iRules document
    F5-->>Tokens: None
    Tokens->>F5: object_operands(input)
    F5-->>Tokens: operand tokens
  end
  Tokens-->>Entry: Vec of RawToken
```

The call sites change with it. Today `semantic_tokens` has 14 public entry
points, one per combination of inputs the caller holds (`coarse` runs the
analyser itself), and its document paths call `tcl_bigip` and `tcl_irules`.
After, there is one entry point, and the input carries what the caller has.

**Before:**

```rust
let tokens = tcl_lsp_core::semantic_tokens::full_with_cu_and_analysis(
    source, profile, &registry, Some(&unit), Some(&analysis),
);
```

**After:**

```rust
// sketch; f5_tokens is tcl-ide-f5's TokenContributor, linked by the entry point
let input = DocumentInput {
    text: source,
    environment: &environment,
    facts: generation.view(&environment.entry_selection()),
    context: &document.context,
    document: &document.facts,
};
let tokens = tcl_ide_tokens::semantic_tokens(&input, &[&f5_tokens]);
```

`tcl-ide-f5` implements them over `tcl-bigip` and `tcl-irules`;
`tcl-ide-sslictcl` over `tcl-sslictcl`, until item 457. SslicTcl's findings
then come from the generic declaration reader (`tcl-decl-reader`, item 453),
which reads the document grammar from the `tcl-lib-sslictcl` image through
`input.facts` and emits its codes into `DocumentFacts`. `tcl-ide-diagnostics`
reports them like any other finding, so no adapter is left
([365](../registry/model/365-spectcl-sslictcl.md)), and 457 deletes
`tcl-ide-sslictcl`. Entry points (the server session, the
CLI, MCP) link the adapters they want and pass them in. `f5-cli`, which needs
formatting but no LSP features, links `tcl-ide-format` and no adapter.

`diagnostic_policy`'s `Producer` enum keeps one variant per producer family,
but each producer owns its conversion into `Finding`, as `f5-xc` already does.
`ConfigDiagnostic`'s conversion moves into `tcl-ide-f5`.

### Tests and dev-dependencies

- **`tcl-codegen`** is dropped: `issue_2507.rs` calls the owner,
  `tcl_native_plan::codegen_helpers::tcl_list_element` (to `tcl-native-plan` in
  step 11).
- **`tcl-spectcl`** is dropped: the roster test takes `tcl-dialect-jim`
  (item 264) as a dev-dependency; until that crate exists it moves to
  `tcl-lsp-it` (288).
- **The test features go.** `diagnostic_policy::truth_table` and
  `check_payload::family_fixtures` move to a dev-only crate,
  `tcl-ide-diagnostics-fixtures`, above `tcl-ide-diagnostics`. `tcl-cli`,
  `tcl-mcp` and the server's handler crates take it as a dev-dependency, and
  nothing compiles `tcl-ide-diagnostics` twice. In each of the three
  manifests:

**Before:**

```toml
[dev-dependencies]
tcl-lsp-core = { path = "../tcl-lsp-core", features = ["truth-table", "transport-fixtures"] }
```

**After:**

```toml
[dev-dependencies]
tcl-ide-diagnostics-fixtures = { path = "../tcl-ide-diagnostics-fixtures" }
```
- **`src` tests** move with their module.
- **`tests/`** (53 files, 33k lines): 10 files name one group and move to it;
  27 (22k lines) name several; the rest name only crate-root items or
  harness code. Each of those goes to the highest crate it
  names when that crate's normal cone holds the others, and otherwise to
  `tcl-lsp-it`. `tests/conformance` (`libtest-mimic`, `harness = false`)
  moves to `tcl-lsp-it`.

No crate's dev-dependencies then name a crate above it. `tcl-test-support`
(layer 2) stays a dev-dependency where the C Tcl oracle tests need it.

### Decisions

- **Groups by graph, not by LSP request.** `definition` is split, because 34
  modules use its position helpers (`LspRange` 129 uses, `byte_offset_at` 96)
  and 20 use its resolution (`CallResolution` 121). Keeping it whole would put
  every feature above navigation.
- **One names crate below the features.** Navigation, hover, completion,
  rename and tokens all resolve names. Today that layer is spread over 20
  modules; under item 84 it becomes the client of the one binding walk.
- **Adapters, not domain crates implementing the traits.** If `tcl-bigip`
  implemented `TokenContributor` itself, `f5-cli` and `bigip-report-gen`
  would build the feature crates. Adapters keep the domain crates below the
  features and the features free of the domain.
- **Inputs, not runs.** A feature crate never runs the analyser, so an
  analyser edit rebuilds `tcl-diagnostics` and the database, not the
  features (CSD's "an edit to the analyser" gain extends up the stack).
- **No session state here.** Dialect selection, the configuration stack
  (`config_ini`'s layers) and the rename tier plan are the shared
  `tcl-session` crate's (decision D-M, items 104, 109 and 113), at rank 1
  beside `tcl-ide-model`; 290 creates it. `tcl-ide-edit` runs the tiers that
  plan names over `DocumentInput`s, for the server, the CLI and MCP alike.

### Open questions

- **Is `tcl-ide-names` too large at 19k?** Settle with item 259's edit
  measurement: if a names edit and a hover edit rebuild the same set, split
  `definition`'s resolution from the symbol modules.
- **Do the fixture functions need private access?** If `truth_table` reads
  private policy state, it needs a narrow public constructor. Settle by
  moving it and listing what fails to compile.
- **Merge `tcl-ide-symbols` into `tcl-ide-model`?** It is 3.2k lines. Merge
  if its edits never isolate (item 259).
- **Where does the workspace index's cache live?** `workspace_index` holds
  memos. Item 90's last step decides between deletion and `tcl-db`.

## Work list

1. Seed a `module-layers` ledger for `tcl-lsp-core`
   (`docs/work/name-handling/ownership/lsp-core-module-layers.tsv`) with the
   table above; the gate reports the back-edges.
2. Move the domain code into `tcl-ide-f5` and `tcl-ide-sslictcl` behind the
   traits; drop `tcl-bigip`, `tcl-irules` and `tcl-sslictcl` from
   `tcl-lsp-core`'s dependencies.
3. Clear the back-edges in the table, in `tcl-lsp-core`, one kind per change.
4. Replace the 86 analyser calls with an `&AnalysisResult` input, module by
   module; the callers in the server and MCP run or fetch the analysis. (The
   input becomes `&dyn DocumentFacts` after `tcl-semantic`; that change
   follows the extraction and moves no crate.)
5. Move the profile helpers to `tcl-catalogue`; rewrite their callers.
6. Move the test features into `tcl-ide-diagnostics-fixtures`; drop
   `tcl-codegen` and `tcl-spectcl` from the dev-dependencies (item 270).
7. Extract the crates bottom up: `tcl-ide-model`, `tcl-ide-names`,
   `tcl-ide-diagnostics` and `tcl-ide-workspace`, `tcl-ide-symbols` and
   `tcl-ide-format`, the rank-5 crates, `tcl-ide-edit`. Each extraction
   rewrites its consumers; no `tcl-lsp-core` re-export stays. `tcl-lsp-core`
   is deleted after the last.
8. Update `deny.toml` and the rank ledger; regenerate the four WASM
   lockfiles.

## Verification

Done when `tcl-lsp-core` no longer exists, the rank gate passes with no
exception for these crates, and:

- `cargo tree -p tcl-ide-tokens -e normal` lists no `tcl-bigip`, `tcl-irules`
  or `tcl-sslictcl`, and no `tcl-ide-*` crate's tree does;
- no `tcl-ide-*` crate names `Analyser` or `optimise_with_dialect`;
- after `DocumentFacts` lands, no `tcl-ide-*` crate's tree lists `tcl-db` or
  `tcl-diagnostics` (the exception rows are deleted);
- `cargo tree -p tcl-ide-X` (all edges) lists no crate above it for every X;
- the LSP end-to-end suite and the semantic-token goldens pass, and MCP and
  CLI JSON output is byte-identical on the golden corpus.

Record:

- each crate's cone (deduplicated); today `tcl-lsp-core` is 134 normal, 199
  with dev-dependencies;
- rebuild count for a `hover.rs` edit (today `tcl-lsp-core` plus 10 direct
  dependents; target `tcl-ide-assist` and its dependents only, which today's
  uses make the server's navigation crate and MCP, not the CLI, `f5-cli` or
  the spec studio), and for a `tcl-bigip` model edit (target: no `tcl-ide-*`
  crate but `tcl-ide-f5`);
- analysis latency on the corpus, release build: the inputs-not-runs change
  must not add an analysis per request.

## Risks

- **Analyses run twice.** Where a feature ran its own analysis it may have
  used different inputs from the server's. Making it an input can change
  results. Golden diffs catch it; each difference is a bug in one of the two.
- **Generic `pub(crate)` items become `pub`.** Every cross-group reference
  (thousands, not only the 86 back-edges) crosses a new boundary. Each crate exposes an `api` module (CSD principle 3).
- **Concurrent edits.** `hover.rs` and others are being edited now (the tree
  has uncommitted changes in `tcl-lsp-core/src/hover.rs`). Moves wait for
  that work to reach a clean point.
- **WASM.** `tcl-lsp-server-wasm` and `tcl-spec-studio-wasm` gain about 13
  path crates in their lockfiles; `tcl-explorer-wasm` loses `tcl-lsp-core`
  after 288 and gains none. `tcl-spec-studio-wasm` drops `tcl-bigip`,
  `tcl-irules` and `tcl-sslictcl`, since the studio needs only
  `tcl-ide-format` and `tcl-ide-names`.

## Corrections to the overview

- The task and plan describe `tcl-lsp-core` as "245k lines of production
  code". 245k is `wc -l` over `src` including tests; production is 132k.
- The tidy plan's dependency rule names `tcl-bigip`, `tcl-irules` and
  `tcl-sslictcl` as contributing "registry and profile data and hooks". In
  `tcl-lsp-core` they contribute document kinds, tokens, findings, navigation
  and actions; the registry data part belongs to items 118 and 264.

## Review fixes (26 November 2026, deep review)

- **C1, O2, O3 (workspace side):** `DocumentInput` is now `{ text,
  environment, facts: FactView, context: &ContextIntervals, document: &dyn
  DocumentFacts }` (decision D-C). `DocumentFacts` is in `tcl-model`, since
  `AnalysisResult` cannot move there. Feature crates reach no `tcl-db` or
  `tcl-diagnostics`; the dependency table's interim edges are exception rows.
  The extraction moves code with today's inputs and is not gated on the new
  types (owner priority).
- **O8:** `tcl-ide-sslictcl` is settled as an interim adapter, deleted by item
  457 when the generic declaration reader (`tcl-decl-reader`) supplies the
  findings.
- **W5:** dialect selection, configuration and the rename tier plan are
  `tcl-session`'s, not a feature crate's.


## As built on 4 December 2026

### Items 289 and 315

The workspace contains eleven protocol-neutral feature crates and the
`tcl-ide-f5` and `tcl-ide-sslictcl` adapters. Native and WASM servers,
the CLI and MCP use the feature owners directly. The old core crate and
its module map are gone. Entry points select the profile, and the providers
use the retained analysis and resolved source inputs. Loader surveys,
rename afterimages, formatter analysis and optimisation use host callbacks
or entry-point analysis. Readonly lens and reference providers receive the
existing exact member occurrence census from the host.

The current `tcl-lsp-db` retains its tracked display queries, including
their cancellation and input keys. It sits above the feature projections
at layer 7 rank 7. The compiler split still owns the generic lower
`tcl-db` boundary. No generic IDE provider depends on the LSP database or
a domain adapter.

`tcl-lsp-it` owns the cross-feature and loader integration tests and the
conformance corpus with its oracle receipts. The dedicated conformance
runner still invokes the Tcl and Jim releases separately from ordinary
Rust test shards. Moved tests use the public providers and the retained
source contracts.

A default-feature inverse Cargo tree for `tcl-ide-assist` leads to the
native server and MCP, plus the server integration package. Rename and
hover share lexical cursor geometry from `tcl-ide-model`, so the CLI and
F5 command entry points do not acquire the assist crate through edit.

### Item 316

`tcl-ide-diagnostics` wraps the `tcl-model` diagnostic in `Finding` for
the payload and policy projections. `tcl-ide-diagnostics-fixtures`
supplies the truth table and transport families as a dev-dependency of
the adapters and integration tests. The truth table calls the real
standalone analysis through a fixture host. Its test-only configuration
does not enable features on `tcl-ide-diagnostics`.
On 4 December 2026, the combined CLI, MCP and server test-and-build
sequence reused one diagnostics compiler artifact. All seven fixture
tests agree by name with the pre-split revision.
[Fixture verification](../../work/name-handling/handover/316/README.md#completed-host-comparison-on-4-december-2026)

Workspace Clippy, all 50 xtask gates and the host lockfile check passed
at `1a63110b`. The 4 December native comparison completed for all three
integration packages at that revision. The test-only host preserves the conformance
failure-name set. The public core comparison has 16 new failing names
and one fewer from the preceding suite. Items 574–581 record the new
cases and their observed behavior. The database and server have no new
failures against the preceding stage. Both public server policy integration tests
passed. The complete CLI and MCP golden comparisons distinguish 386
changed records, all accounted for by the three W214 fixtures in item
589. The item 259 hover edit rebuilds five workspace packages, down
from seventeen before the split, and rebuilds no domain crate. A BIG-IP
model edit rebuilds only the F5 adapter among IDE crates. The exact
pre-split release build fails at the compiler imports tracked in item
570, so the paired latency comparison has no result.
[Verification evidence](../../work/name-handling/handover/289/README.md#completed-native-integration-comparison-on-4-december-2026)

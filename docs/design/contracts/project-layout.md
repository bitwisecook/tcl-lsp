# Project layout contracts

Where a change belongs. This names the boundaries between the language
pipeline, the analyser, the LSP protocol surface, and the developer tools, so
a change lands in the layer that owns it.

The product is a **Rust workspace** (see
[`Cargo.toml`](../../../Cargo.toml) `[workspace] members`).  Every crate
lives under `rust/`. The crate dependency direction runs from the leaf value types
up to the binaries, and is enforced by cargo's own dependency graph.

| Crate | Role |
|-------|------|
| `tcl-core-types`, `tcl-platform`, `tcl-dialect`, `tcl-version`, `tcl-userdirs` | Graph leaves — value types, platform helpers, the dialect vocabulary (`DialectSet`, `TclVersion`, `DialectProfile`), the version every binary reports, and the per-user cache / config / state directories.  Depend on nothing project-local. |
| `tcl-expr` | Expression trees, operator grammar, dialect-selected syntax validation and expression evaluation callbacks. |
| `tcl-value-syntax` | Counted list and dictionary values, native strings, serialization, and dialect-specific character units. |
| `tcl-lexer`, `tcl-syntax` | Tcl lexical grammar and shared syntax utilities. |
| `tcl-source` | Configured lossless CST, command segmentation, word geometry, source provenance, spelling suggestions and structural recursion limits. Depends only on foundation owners, with no registry or compiler edge. |
| `tcl-names` | Source-key descriptors: namespace, command, source-origin, variable-cell and signature-name keys (`SourceNamespaceKey`, `SourceCommandKey`, `CommandAllocationSite`, `SourceOriginId`, `ExecutedScriptSource`, `BindingKind`, `Place`, `VariableCellKey`, `VariableExecutionFrame`). They intern to `tcl-core-types`' `*Ref`s and carry no binding authority. Depends on the foundation owners, `tcl-native-model`, `tcl-runtime-api` and the registry core; never on the compiler. |
| `tcl-values` | The value kernel: the SCCP constant lattice (`LatticeValue`, `ConstValue`), the compile-time expression evaluator over `tcl-expr`'s walker with its `FoldPolicy`, the analysis-services evaluation (`evaluate_expression`) and the lexical variable-reference projections (`CellPlace`, `variable_word_place`). A client's native evidence crosses it as a type parameter. Depends on `tcl-source`, `tcl-names`, the foundation owners, `tcl-native-model`, `tcl-runtime-api` and the registry core; never on the compiler. |
| `tcl-model` | The analysis vocabulary, with no algorithms: the result lattices (`BoundedSet`, the completion-code lattice and completion obligations). Depends on `tcl-core-types` and the registry core, and may name `tcl-source`, `tcl-names` and `tcl-values`; never the compiler. |
| `tcl-ir` | The IR and CFG data types (`Module`, `Script`, `CommandTokens`, `Statement`, `Procedure`, `CfgModule`, `BasicBlock`, the procedure and method inventories) and their span rebasing, generic over a `Facts` carrier that names the per-command, script, function, module, method and variable-context records an analysis attaches. Builds no IR. Depends on `tcl-model`, `tcl-source`, `tcl-names`, the foundation owners, `tcl-native-model`, `tcl-runtime-api` and the registry core; never the compiler. |
| `tcl-binding` | Command and variable binding over `tcl-ir`'s types: the binding walk and its reports (`command_binding`, whose `ir`, `cfg` and `ir_facts` name the IR at binding's receipts), the registry invocation adapter and the source-structure queries over a finished report (`registry_invocation`), realms, signature scans, variable resolution and its proofs, the analyser's declaration records (`declarations`) and the IR helpers. `native` names the binding facts the crates above read (native admission, the compiled preflight, mutation scans, the source procedure-call and word-data queries). Builds no IR and runs no pass. Depends on `tcl-ir`, `tcl-model`, `tcl-values`, `tcl-source`, `tcl-names`, the foundation owners and the registry core; never the compiler. |
| `tcl-lowering` | Lowering into `tcl-ir`'s types with binding's facts (`lowering`, `lowering_hooks`), CFG construction (`cfg_builder`, `cfg_layout`, `loops`), the SSA family (`ssa` with `ssa::uses`, `memory_ssa`, `state_ssa`, `cell_state_ssa`, `effect_ssa`, `def_use`), slot allocation, the native byte-compilation admission and the recorded-word decoders (`word_values`). `native` names the entries codegen and the native plan read (the codegen CFG build, the native byte-command plan, the source-script helpers). Depends on `tcl-binding`, `tcl-ir`, `tcl-model`, `tcl-values`, the foundation owners and the registry core; never the compiler or the catalogue. |
| `tcl-analysis` | The per-function analysis tier over `tcl-lowering`'s CFG and SSA: SCCP (`sccp`), value transfer (`value_transfer`), type inference (`type_infer`), intervals (`intervals`, `interval_bounds`), static loops, side effects, value shapes, the data-flow graph, condition facts and expression rewrites (`native` names the original literal-argument decoder native compilation reads); and the executable IR (`executable_ir`, `world_state_ssa`, `dispatch_proof`, `semantic_analysis`). It reads the callee summaries it needs through its own `procedure_summaries::ProcedureSummaries` trait, which the compiler's interprocedural pass implements, and defines the shared emission inputs (`emission`) and variable escape facts (`escape_facts`). Depends on `tcl-lowering`, `tcl-binding`, `tcl-ir`, `tcl-model`, `tcl-values`, the foundation owners and the registry core; never the compiler or the catalogue. Its `test-support` feature (the evaluated-region fixture) is enabled only through `tcl-unit/test-support`. |
| `tcl-unit` | Tcl pipeline over `tcl-lowering`'s IR, CFG and SSA and `tcl-analysis`'s per-function passes: the compilation unit, the unit-reading SSA source view (`ssa_source_view`) and proven-value queries (`value_queries`), the source read scans the optimiser and the analyser share (`source_reads`), the method dispatch barrier (`method_barrier`), and the whole-unit analyses (taint, var-escape, interprocedural, shimmer, GVN). The `test-support` feature exposes test fixtures to `tcl-compiler-it` and `tcl-codegen-it`. |
| `tcl-native-plan` | What a backend reads to compile a function natively: native lowering (`native_lowering`), the AOT proof plans (`common_aot_plan`, and the integer-add proof named through `api`), the representation plan, backend selection (`backend_registry`), the per-region plan (`mixed_region_plan` with the `MixedPlans` extension on `tcl-analysis`'s semantic bundle), the retained native-frame slots (`original_slots`), the folding helpers the emitters share (`codegen_helpers`) and the Tcl 8.4 refusals (`compile_84`, private; its entry is `api::compile_failure`). `api` names the entries the code generators read from otherwise internal modules. Consumes retained analysis through `tcl-analysis`’s emission interface. Depends on `tcl-analysis`, `tcl-lowering`, `tcl-binding`, `tcl-model`, the foundation owners and the registry core; never the catalogue. The target-family contract it selects against is `tcl_model::target_contract`. |
| `tcl-diagnostics` | The diagnostics over a built unit: the analyser (`analyser`: `Analyser`, `AnalysisResult` and its `BodyReport` implementation, the walk's diagnostics), the compiler checks (`compiler_checks`), auto-path evaluation (`auto_path_eval`), the dead-store finder (`dead_stores`), regex-source checks and the issued-diagnostic carrier (`issued`). `rules` defines the `UnitRule` and `SiteRule` interfaces a domain crate contributes checks through, registered as a `RuleSet` with `Analyser::with_rules`. Above `tcl-unit`. Depends on `tcl-analysis`, `tcl-lowering`, `tcl-binding`, `tcl-model`, the foundation owners and the registry core; never the catalogue or `tcl-optimiser`. |
| `tcl-optimiser` | The source-rewrite optimiser: the passes (O100–O127), the pass manager and its profiles, `Optimisation` and the issued rewrite reports, and `original_body_optimiser_report` over a `BodyAnalysisCapsule`. Above `tcl-unit`. Depends on `tcl-analysis`, `tcl-lowering`, `tcl-binding`, `tcl-model`, the foundation owners and the registry core; never the catalogue or `tcl-diagnostics`. |
| `tcl-codegen` | Bytecode and WASM emission, including WASM plan selection over `tcl_analysis::emission::ModuleAnalysis`. Native plans come from `tcl-native-plan`. Its normal dependencies exclude `tcl-unit`, `tcl-diagnostics` and `tcl-optimiser` ([design](../build-time/292-codegen.md)). |
| `tcl-compile` | The drivers over `tcl-codegen`: the bytecode compile service (`compile_service`, Tcl source to a module through lowering, inlining and emission) and reference-body inlining (`inlining`). A consumer that compiles source names it; one that only emits or formats names `tcl-codegen` alone ([design](../build-time/292-codegen.md)). |
| `tcl-native-model` | The interpreter model the engines and the registry's compile recipes share: `InvocationDialect`, the execution policies an invocation is selected under, and the `native_*` protocols, tables and recipes that model C Tcl and Jim internals. Depends only on foundation owners, with no registry or compiler edge. |
| `tcl-registry` | Command / dialect registry (per-command specs, arity, subcommands, arg-roles) + canonical dialect detection. |
| `tcl-bytecode-tables` | Literal and local variable tables, native literal allocation recipes and source error regions. Shared by the compiler, bytecode artefacts and the standalone WASM runtime, with no opcode or encoding dependency. |
| `tcl-bytecode`, `tcl-runtime-api`, `tcl-cmd-core`, `tcl-vm`, `tcl-vm-cli` | Bytecode model, runtime API, per-command runtime, the bytecode VM, and its `tclvm` CLI. |
| `tcl-engine-api`, `tcl-engine-tclvm`, `tcl-engine-wasm`, `tcl-cshim` | The engine-neutral Tcl extension interface, the `tcl-vm` engine behind it, the runtime compiled to `wasm32` as an engine under wasmtime (with the C extensions built for it), and the C Tcl extension shim over it. |
| `tcl-host-c-abi` | Safe native thread numeric-environment access and explicitly loaded, digest-checked Tcl 8.4 integer updater over the host C ABI. Depends on `tcl-platform`, libc and SHA-256; contains the reviewed errno/conversion/dynamic-library unsafe boundary. |
| `tcl-source-store` | Closed-file access, file URI projection and script decoding for loaders and tools. |
| `tcl-ide-model` | Editor position and edit geometry, and wire session identities shared by IDE features. |
| `tcl-spectcl`, `tcl-spec-hooks`, `tcl-spec-studio` | SpecTcl runtime pack support (`.tclspec` loader, pack discovery, compiled-pack cache, registry insertion), the sandboxed hook host, and the spec-studio field schema / draft model / renderers behind the web UI. |
| `tcl-regex` | Tcl regex engine port. |
| `tcl-irules`, `f5-xc`, `tcl-diagram` | iRules metadata, analysis and diagnostic rule registration, the iRules → F5 Distributed Cloud translator, and the LSP-independent structural / control-flow diagram extractor. |
| `tcl-ide-*` | Protocol-neutral editor features, workspace inventories and adapters for vendor extensions. |
| `tcl-db` | Incremental analysis, source publications and retained facts for CLI, MCP and LSP. |
| `tcl-lsp-server` | Native LSP server binary (`tcl-lsp-server`), on `tower-lsp-server` 0.23. |
| `tcl-cli`, `tcl-cli-support` | The unified `tcl` CLI binary + shared CLI plumbing. |
| `tcl-mcp` | Native MCP server binary (`tcl-mcp`) — the tool surface Claude skills / Codex call. |
| `tcl-explorer` | Compiler-explorer verbs behind `tcl explore` (and the embedded web GUI's `tcl explore --serve`). |
| `tcl-pkg`, `tcl-debugger`, `tcl-fuzz`, `tcl-irule-test`, `tcl-sandbox`, `tcl-host-native` | Tcl package manager, interactive debugger, differential fuzzer, iRule simulation adapter, sandbox, and native host bridge. |
| `tcl-pkg-model` | The `tclpkg` data model — manifest, lockfile, versions, errors, and a package's dependency tier. Split from `tcl-pkg` because the pack loader (`tcl-spectcl`) reads it and must not depend on the package manager, whose network, archive and sandbox code does not build for the browser hosts. `tcl-pkg` re-exports its modules. |
| `tcl-sslictcl` | SslicTcl — declarative offline TLS configuration, certificate, trust, and assessment model. |
| `tcl-test-support` | Shared tclsh discovery and source-tree location for the conformance suites. |
| `bpf-tcl`, `bpf-tcl-ir`, `bpf-tcl-codegen` | Experimental Tcl→BPF backend. |
| `xtask` | Build / codegen / check-gate runner (`cargo xtask …`) — editor-settings and catalogue generation, DiagCode-table drift checks, docs index-link validation. |
| `xtask-backing` | The `command-backing` gate (`cargo xtask-backing command-backing`): the one gate that links both engines, kept out of `xtask` so the other gates build neither. |

The three shipped binaries are cargo bins: `tcl` (crate `tcl-cli`),
`tcl-lsp-server` (crate `tcl-lsp-server`), and `tcl-mcp` (crate `tcl-mcp`).

The BIG-IP configuration, device, query and report code lives in its own
repositories. tcl-lsp pins each by commit in `rust/<repository>.rev`, and
`make ensure-bigip-control-rs` checks them out under `rust/.deps/` before
Cargo runs. The root `[patch]` table resolves their Tcl crates to this
workspace, so every build links one set of Tcl types.

| Project | Owns | Used here by |
| --- | --- | --- |
| [bigip-conf-tree-rs](https://github.com/bitwisecook/bigip-conf-tree-rs) | Typed BIG-IP configuration, parsing, object references and configured profile stacks | `bigip-conf` |
| [bigip-archive-rs](https://github.com/bitwisecook/bigip-archive-rs) | UCS, SCF and QKView archive reading | `bigip-conf`, `f5q-cli` |
| [bigip-conf-rs](https://github.com/bitwisecook/bigip-conf-rs) | Configuration validation, transformation and SecureVault (`bigip-conf`, `bigip-f5mku`) | `tcl-ide-f5`, `tcl-lsp-commands`, `f5-explain`, `tcl-mcp`, `tcl-irule-test` |
| [bigip-control-rs](https://github.com/bitwisecook/bigip-control-rs) | iControl REST, tmsh and SSH connections and the managed appliance adapter | `f5q-cli` |
| [f5q-rs](https://github.com/bitwisecook/f5q-rs) | The F5Q query engine (`f5q-query`), the `f5-query` CLI (`f5q-cli`), its manual and its releases | `tcl-lsp-commands` (linked objects and clean-up) |
| [bigip-report](https://github.com/bitwisecook/bigip-report) | The estate report generator, its browser build and its Pages site | Nothing in tcl-lsp |

Outside the Cargo workspace:

| Path | Role |
|------|------|
| `editors/` | Editor integrations — VS Code (TypeScript), Zed (Rust cdylib), JetBrains (Kotlin), plus Neovim / Emacs / Helix / Sublime configs. |
| `runtime/rust/` | Rust-compiled WASM runtime (crate `tcl-runtime`) the compiler's WASM codegen targets. |
| `rust/*-wasm`, `rust/tcl-lsp-server-wasi`, `rust/zed-query-check` | Crates named in `[workspace] exclude` — the wasm32 cdylib facades (`tcl-explorer-wasm`, `tcl-spec-studio-wasm`, `tcl-lsp-server-wasm`, `tcl-vm-wasm`), the WASI LSP transport, the tree-sitter grammar gate.  Their generated glue needs `unsafe`, which the workspace `unsafe_code = "forbid"` lint bans; each has its own `make` target. |
| `samples/` | Sample Tcl, iRules, and BIG-IP configs. |
| `docs/` | Design docs, KCS notes, references, perf reports. |
| `scripts/` | Build, release, capture, and dev automation (shell). |

## Decision rules / contracts

The crate boundaries are the single source of truth, enforced by cargo's
dependency graph (a crate can only use what it declares in
`Cargo.toml`).  Summary of the intended direction:

1. **`tcl-core-types`, `tcl-platform`, `tcl-dialect`, `tcl-version` and
   `tcl-userdirs` are graph leaves.**  No dependency on any higher project
   crate — every other crate may depend on them without cycles.
2. **Shared tables stay below bytecode instructions.** `tcl-bytecode-tables`
   owns `LiteralTable`, `LocalVarTable`, native literals and `ErrorRegion`.
   `tcl-native-plan` and `runtime/rust` depend on these tables directly;
   `tcl-bytecode` re-exports them for assembly consumers. Opcodes, layout,
   instruction metadata and formatting stay in `tcl-bytecode`. Compiler
   native-entry test fixtures may use the VM and assembly as dev-dependencies;
   production analysis never takes that edge. Check the production graph with
   `cargo tree -i tcl-bytecode -e normal`.
3. **The compiler stack stays below the analyser-and-up stack.**
   `tcl-lexer`, `tcl-syntax`, `tcl-unit`, `tcl-codegen`, `tcl-compile` and
   `tcl-registry` do not depend on `tcl-ide-*`, `tcl-lsp-server`, or the
   CLI/MCP crates. The unit crate sits above `tcl-analysis` and below
   `tcl-native-plan`, `tcl-diagnostics` and `tcl-optimiser`. Shared algorithms
   live with their semantic owners. The [crate-split design](../compiler/crate-split-design.md)
   records the boundaries, and the `cargo-deny` wrappers in `deny.toml` give
   each protected crate's permitted dependants.
4. **The registry is data, over the interpreter model.**  Dialect spec
   packs live in `tcl-registry`; they describe commands (arity,
   subcommands, arg-roles) and are reload-safe. The registry core holds the
   command vocabulary and its resolution. `tcl-native-model` holds the
   interpreter model below it, with the compile vocabulary the engines read
   (`SemanticOperationId`, `IntrinsicId`, `Arity`, the typed lowering and
   codegen hook IDs, and the native compile spec). Among workspace crates it
   depends only on `tcl-dialect`, `tcl-syntax`, `tcl-lexer`,
   `tcl-core-types`, `tcl-cmd-core` and `tcl-runtime-api`, never on
   `tcl-registry`, and `cargo xtask crate-layer` checks that. The registry
   re-exports what moved at its old paths. A selector that reads specs or
   the registry's word view stays in the registry, under the same module
   name. Neither reaches into a compiler or analysis crate. Per-command
   value specialisations (`CommandSemantics` statics and the semantics types
   only one surface uses) live in the surface crate that installs the
   command, such as `tcl_dialect_tcl::value_transfer`; the registry core keeps
   the `CommandSemantics` trait, the shared vocabulary (`ConstOps`,
   `ConstValue`, `reference_body`, `resolved_invocation`) and anything a spec
   static calls. The value-transfer driver lives in `tcl_analysis::value_transfer`,
   and `cargo xtask crate-layer` checks that no other crate defines its items.
4. **The `tcl-ide-*` crates own editor features.** Entry points supply current
   analysis inputs. The server crate owns the `tower-lsp-server` wiring and
   advertises `ServerCapabilities` during `initialize`.

   `tcl-source-store` supplies closed-file access, URI projection and script
   decoding to the LSP stack and the SpecTcl loader. The loader retains pack
   notice geometry from `tcl-source`. `tcl-ide-edit` selects code actions from
   that geometry and the host’s current document analysis.

5. **Developer tools sit above the compiler, beside the server.**
   `tcl-cli`, `tcl-explorer`, `tcl-pkg`, `tcl-debugger`,
   `tcl-fuzz`, and the F5 query/XC crates consume the compiler /
   registry / VM but are not consumed by them. What a lower crate needs of
   one of them lives below it instead: the pack loader reads a package's
   manifest and lockfile through `tcl-pkg-model`, and the per-user
   directories through `tcl-userdirs`, and neither pulls the package
   manager into the loader.

   `tcl-cli` depends on `tcl-lsp-server` for one verb: `tcl report` hosts
   the server in-process and asks it for the issue report, which has one
   builder ([issue-report.md](issue-report.md)). Nothing in the server
   depends on the CLI.
6. **AI integrations sit above the LSP.**  `tcl-mcp` exposes analysis as
   MCP tools on top of the LSP-core and tooling crates; nothing below it
   depends on it.

### MCP build provenance

The repository MCP configuration launches `scripts/tcl-mcp`, which runs
`cargo run --locked` from its checkout each time a client starts a server.
Cargo checks the binary and its dependencies against the workspace source.
The transport adds the build stamp to every completed tool result, including
tool errors, under `_meta["io.github.bitwisecook/tcl-lsp-build"]`. It contains
the MCP build script's UTC Unix timestamp (`SOURCE_DATE_EPOCH` if supplied),
the resolved version, and the revision from `tcl-version`. A build from an
export with no Git revision supplied returns `null` for `sourceRevision`.

## When you add a new module

- New parsing / analysis passes must expose stable, reusable facts.  Put
  them in the crate that matches what the code does, not where the caller
  lives (registry facts → `tcl-registry`; compiler passes →
  `tcl-unit`; editor feature logic → the owning `tcl-ide-*` crate).
- Editor- or transport-specific adaptation belongs in `tcl-lsp-server`
  or the editor package.
- A new developer command (CLI verb, codemod, debugger) belongs in the
  relevant tooling crate.  A brand-new binary gets its own crate with a
  `[[bin]]` and is added to `[workspace] members`.

## When you move behaviour between crates

- Remove legacy paths in the same change; do not leave compatibility
  re-exports behind.
- Update all downstream consumers (other crates, `rust/**/tests/`) to
  import the new path directly.
- If a move introduces a new crate-to-crate edge, add the dependency to
  the consumer's `Cargo.toml` and check it does not create an
  unwanted upward edge (compiler depending on the server, registry
  depending on codegen, …).

## Anti-patterns

- A leaf crate (`tcl-core-types`) depending on a higher crate.
- A compiler crate reaching into the LSP or CLI crates for a small
  helper — lift the helper down to a leaf or duplicate it conservatively.
- A registry spec reaching into a compiler internal beyond the
  registry/parsing surface.  Spec data must be reload-safe.
- "Compatibility shim" crates or modules that exist solely so legacy
  code keeps working.  Rewrite the callers.

## File-path anchors

- [`Cargo.toml`](../../../Cargo.toml) — `[workspace] members` and the
  per-crate `[[bin]]` entries (`tcl`, `tcl-lsp-server`,
  `tcl-mcp`).
- [`AGENTS.md`](../../../AGENTS.md) — the agent guide; links here for the crate map.

## Test anchors

- `rust/tcl-lsp-server/tests/e2e.rs` and its `e2e/` module tree — the native
  LSP end-to-end suite, one module per feature area plus an
  `issue<N>_*` module per pinned regression.
- `rust/tcl-lsp-server/tests/e2e/commands.rs` — the workspace
  `executeCommand` handlers, including the registry-backed ones, driven
  end-to-end against the packaged server.
- `rust/tcl-lsp-server/tests/smoke.rs` and its `smoke/` module tree — the
  per-feature smoke suites (completion, definition, hover, folding, inlay
  hints, signature help, document symbols, diagnostics delivery), sharing
  one test binary the way `e2e.rs` does.

## Discoverability

- [`AGENTS.md`](../../../AGENTS.md) — the agent guide's one-paragraph layout.
- [`shared-utility-contracts-rust.md`](shared-utility-contracts-rust.md) —
  ownership rules for the cross-cutting helpers.
- [`pipeline-lsp-first.md`](pipeline-lsp-first.md) — pipeline layering
  for LSP use cases.

`tcl-bigip-schema` is the BIG-IP configuration-data owner, below `tcl-bigip`
and independent of the command registry. Generic adapters consume its typed
schema through `tcl-bigip::schema`.

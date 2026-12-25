# Design documentation

This folder is the home for technical documentation about how tcl-lsp is
built: architecture, contracts, interfaces, data-structure references,
pipeline internals, and pass/fact ownership. Technical jargon and
specialist terms are allowed here — design docs describe how the system
is structured and why, and assume the reader can read the code.

If you are writing a user-facing answer, a how-to, a Q&A, or a feature
description, it belongs in [`docs/kcs/`](../kcs/README.md) instead. The
rules for the KCS/documentation split live in
[`docs/kcs/STYLE.md`](../kcs/STYLE.md).

Documents are filed by area, one folder per area.

## analysis/

How the analyser decides what a name denotes and what a value holds.

- [name-resolution.md](analysis/name-resolution.md) — the resolution model
  for commands, variables, classes, and expr functions: the one-resolver
  invariant, the document / workspace / autoload tiers, command names held
  as data, the `VAR_LINK` model, TclOO dispatch chains, and the deliberate
  abstentions.
- [name-resolution-c-conformance.md](analysis/name-resolution-c-conformance.md)
  — the same four name kinds as extracted from the C sources, with the
  8.4 → 9.1 matrix pinned to C-Tcl permalinks.
- [name-resolution-proofs/README.md](analysis/name-resolution-proofs/README.md)
  — legacy naming records and development notes; recorded Tcl executions use
  the [Tcl execution evidence standard](contracts/tcl-execution-evidence.md).
- [original-property-self-selector-candidates.md](analysis/name-resolution-proofs/original-property-self-selector-candidates.md) — typed direct self selectors and checked source-census conditions.
- [import-order-source-graph.md](analysis/import-order-source-graph.md) — the
  load order derived from the `source` and `package require` graphs, what it
  lets the wildcard-import tiers rank, and where it abstains.
- [code-importing-examples.md](analysis/code-importing-examples.md) — worked
  `package require` and `source` importing patterns to check the model
  against.
- [tcloo-object-typing.md](analysis/tcloo-object-typing.md) — how
  `set v [Class new]` provenance is harvested so `$v method …` resolves to
  the object's class.
- [tk-widget-instance-typing.md](analysis/tk-widget-instance-typing.md) — the
  same for Tk/ttk: how a widget instance path resolves back to its widget
  class, feeding highlighting, hover, completion, and diagnostics.
- [tk-static-ui-model.md](analysis/tk-static-ui-model.md) — the
  registry-driven widget-tree and geometry model behind the editor and MCP
  previews, with its abstention, size-bound, and stale-document rules.

## compiler/

The multi-pass compiler: pipeline stages, analyses, codegen, optimisation
passes, and ownership matrices.

- [compiler/README.md](compiler/README.md) — the compiler design-doc index;
  every stage, analysis, and pass page is reached from it.
- [closed-native-consumer.md](compiler/closed-native-consumer.md) — private Native execution, detached output and source-rewrite admission.
- [architecture.md](compiler/architecture.md) — the high-level map of the
  pipeline, with diagrams and cross-links to the stage documents.
- [crate-split-design.md](compiler/crate-split-design.md) — why
  `tcl-compiler` is one cycle, the layered crates that replace it, and the
  ordered, ratcheted steps (plan item 90). Each step has its own design in
  `crate-split/`, which holds where it and the overview disagree:
  - [00-test-dependencies.md](compiler/crate-split/00-test-dependencies.md) —
    step 0: the upper stack out of `tcl-compiler`'s tests (items 246, 266–268).
  - [01-module-layers.md](compiler/crate-split/01-module-layers.md) — step 1:
    the `module-layers` gate, its ledgers and the crate ranks (247, 273).
  - [02-tcl-source.md](compiler/crate-split/02-tcl-source.md) — step 2: the
    CST, segmenter and source-site types, and the SpecTcl loader and
    `tcl-sslictcl` onto them (251, 281).
  - [03-tcl-names.md](compiler/crate-split/03-tcl-names.md) — step 3: the
    identity and key closure, and item 77's redesign inside it (248, 274).
  - [04-tcl-values.md](compiler/crate-split/04-tcl-values.md) — step 4: the
    value kernel below binding (280).
  - [05-tcl-model.md](compiler/crate-split/05-tcl-model.md) — step 5: inputs,
    generic `ProcDef`/`ClassDef`, result records and one `Diagnostic`
    (249, 275–277).
  - [06-tcl-ir.md](compiler/crate-split/06-tcl-ir.md) — step 6: the IR
    generic over binding's `Facts` (252).
  - [07-binding-fixpoint.md](compiler/crate-split/07-binding-fixpoint.md) —
    step 7: the edge inventory, the inversion decision and the body-report
    trait (278, 250, 279).
  - [08-tcl-binding.md](compiler/crate-split/08-tcl-binding.md) — step 8:
    `tcl-binding`, and why `tcl-invocation` is not extracted (253, 282).
  - [09-tcl-lowering.md](compiler/crate-split/09-tcl-lowering.md) — step 9:
    lowering, CFG building and the SSA family (254).
  - [10-tcl-analysis.md](compiler/crate-split/10-tcl-analysis.md) — step 10:
    the per-function passes and executable IR, and item 117b (255).
  - [11-tcl-native-plan.md](compiler/crate-split/11-tcl-native-plan.md) —
    step 11: the native plan above the unit, and the hidden API (256, 283).
  - [12-diagnostics-optimiser.md](compiler/crate-split/12-diagnostics-optimiser.md)
    — step 12: `tcl-diagnostics`, `tcl-optimiser`, and the iRules rules in
    `tcl-irules` (257, 284, 285).
  - [13-unit-and-db.md](compiler/crate-split/13-unit-and-db.md) — step 13:
    `tcl-unit`, `tcl-db` and `tcl-compiler-it` (258, 286, 287).
  - [14-caching.md](compiler/crate-split/14-caching.md) — step 14: a
    disposition for every memo, and the three caches that may become
    database queries.
- [compiler-analyser-spectcl-integration.md](compiler/compiler-analyser-spectcl-integration.md)
  — the crate split, the registry split and SpecTcl 3 as one system: the
  facts interface, the fact-to-crate map, one interprocedural summary
  framework, the VM boundary, salsa inputs and the sequencing.
- [bytecode-image.md](compiler/bytecode-image.md) — serialised bytecode in
  the tbcx format on the Tcl 9.1 base, for pack hook bodies and AOT artefacts
  (plan item 311).
- [vm-tcl-9-1.md](compiler/vm-tcl-9-1.md) — the VM's opcode numbering and
  semantics on a Tcl 9.1 base, with 8.4–9.0 behaviour gated by release
  (plan item 312).
- [example-walkthroughs.md](compiler/example-walkthroughs.md) — full pipeline
  traces for progressively complex Tcl scripts.
- [value-transfers.md](compiler/value-transfers.md) — the registry's value
  axis (issue #1943): the consumer interface contract under which the registry owns what an invocation computes and
  writes and the analyser owns the generic operations that apply it — the
  rulings, the answer protocol of result plus ordered storage outcomes, the
  three permissions, the existence rung, completion paths, predicate
  refinement as edge facts, the ordered evaluation state, proc-level
  transfer summaries, and bounded-loop enumeration.
- [value-evaluation.md](compiler/value-evaluation.md) — the evaluation
  contract behind that interface — the direct, expression, and
  declared-implementation routes, the shared cores behind `ConstOps` with
  their admissibility axes, the regexp owner, the bounded engine, one
  analysis context and one memo, budgets and cancellation, target
  semantics, and the `.tclspec` authoring grammar as row shapes.
- [value-transfers-examples.md](compiler/value-transfers-examples.md) —
  worked examples — one program per optimisation and diagnostic code the
  value axis touches and per rung, each with what the tool reports and the
  rule behind it, the open defects the examples witness, and the
  declarations behind the examples as they are written in the Rust command
  registry and in `.tclspec` packs.
- [value-transfers-migration.md](compiler/value-transfers-migration.md) —
  the command-knowledge inventory — what the
  registry owns and what remains elsewhere, what each analysis,
  optimisation, and diagnostic reads, the third-party tiers, the drift gate
  and its ledger, and the validation matrix.
- [registry-consumer-contracts.md](compiler/registry-consumer-contracts.md)
  — the description, identity, and backing contracts under which the
  registry drives the analyser, codegen, and the runtimes: the three
  descriptors (clause grammar, member effect, option effect) behind one
  derived query per axis; the trust and stub rulings; alias identity with
  the loader's stamp rejection, site claims and pack fact stamps the VM
  checks at admission, and per-member guard identities; the take-shipped
  floor and every core command's `runtime_backing`; the dependency-tier
  capability matrix and the workspace overlay; the runtimes' backing query,
  the intrinsic table by family, and the artefact manifest with its context
  pin; rung 3 pack claims, `tcl spec test`, and the manifest's `spec`
  directive with the lockfile's `spec_integrity`; versioned codegen stamps,
  the evidence-gated vendor evaluation point, and package floors; and the
  extension legs. Not built: rung 4's shipped implementation and the
  identity kind codegen chooses from the backing.
- [diagnostic-policy.md](compiler/diagnostic-policy.md) — one diagnostic
  policy owner below every surface (issue #2089): typed producers,
  one `Policy` holding the five documented suppression scopes, default-off
  seeding, severity overrides, the optimiser and shimmer switches, overlap
  precedence and encoding abstention, one `apply` that keeps a suppressed
  finding with its reason, thin adapters for the editor, the CLI, the MCP
  tools, code actions and `tcl opt`, and the truth table every adapter runs.

## contracts/

- [compacted-source-names.md](contracts/compacted-source-names.md) — compacted source-name construction: length-first lowercase spellings checked against the retained lexer configuration.
- [studio-active-source.md](contracts/studio-active-source.md) — live Studio source publication through a Backend-owned lease for the exact `.tclspec` document.
- [runtime-trace-outcomes.md](contracts/runtime-trace-outcomes.md) — original callback Guest outcomes, full typed Host refusal and shared caller transport.

- [runtime-error-code-owners.md](contracts/runtime-error-code-owners.md) — original C error-code headers, selected global/private storage and checked publication.

One contract per file: who owns a surface, what its rules are, and how it
fails.

- [name-handling.md](contracts/name-handling.md) - shared name representations,
  semantic owners and lookup boundaries across all consumers.
- [bigip-object-name-resolution.md](contracts/bigip-object-name-resolution.md) —
  authored slash-domain object candidates, explicit precedence and ambiguity.
- [bpf-name-handling.md](contracts/bpf-name-handling.md) — exact command contracts and independent BPF map symbols.
- [tcloo-linked-member-source.md](contracts/tcloo-linked-member-source.md) — original linked-member source, alias/target geometry and complete edit coverage.

- [callback-surface-inventory.md](contracts/callback-surface-inventory.md) —
  registry-derived executable/callback coverage, the audited external and
  dynamic catalogue, and the generated JSON/Markdown drift gate.
- [command-alias-resolution.md](contracts/command-alias-resolution.md) —
  `interp alias` resolution and argument-role inheritance.
- [command-binding-and-aliasing.md](contracts/command-binding-and-aliasing.md)
  — the one resolution model behind `rename`, `interp alias`, `namespace
  import`/`export`/`forget`/`path`, ensembles, and `::tcl::mathop` /
  `::tcl::mathfunc`, plus the binding lattice that gates compile-time
  resolution.
- [command-registry-event-model.md](contracts/command-registry-event-model.md)
  — command and event registry ownership rules.
- [command-resolution.md](contracts/command-resolution.md) — the one C-Tcl
  command-name resolution algorithm, its consumers, and the tclsh-pinned
  conformance vector gates.
- [command-spec-studio.md](contracts/command-spec-studio.md) — the spec
  studio's schema / draft / renderer layering, the rules its rendered `.rs`
  must satisfy, and the version-range importer behind `tcl spec import`.
- [compiled-scope-and-name-lowering.md](contracts/compiled-scope-and-name-lowering.md)
  — scope class as an explicit lowering output, the "emits-nothing" trap,
  token-faithful eval fallback, and why introspection must read live state.
- [config-precedence.md](contracts/config-precedence.md) — precedence between
  global, project, and editor configuration layers, and the reference
  implementations each behaviour is copied from.
- [cross-file-diagnostics.md](contracts/cross-file-diagnostics.md) — the
  cross-document command lookup share, the cross-file arity envelope, the two
  directions of the `source` graph, and what makes the server abstain.
- [development-environment.md](contracts/development-environment.md) —
  toolchain prerequisites, what the remote-session hook pre-installs, the
  owner of every pinned version, and the build entry points.
- [dialect-detection.md](contracts/dialect-detection.md) — the dialect
  detection priority chain.
- [diagnostic-subjects.md](contracts/diagnostic-subjects.md) — typed naming
  subjects and their shared LSP, CLI, and MCP reporting transport.
- [environment-selection.md](contracts/environment-selection.md) — the one
  vocabulary every dialect picker, setting, flag and directive enumerates,
  the `Language` / `Packages` kind, and the server-owned notice.
- [dialect-stubs.md](contracts/dialect-stubs.md) — dialect command stubs and
  inline stub blocks.
- [differential-fuzzing.md](contracts/differential-fuzzing.md) — the
  differential fuzzing oracle and coverage-guided mutation contracts.
- [docstring-handling.md](contracts/docstring-handling.md) — proc docstring
  extraction, parsing, and formatting.
- [explorer-compiler-coverage.md](contracts/explorer-compiler-coverage.md) —
  the durable compiler artefacts every Explorer front-end must expose.
- [formatter-engine.md](contracts/formatter-engine.md) — formatter
  idempotency and rewrite contracts.
- [irule-test-framework.md](contracts/irule-test-framework.md) — the iRule
  event orchestrator and TMM simulation.
- [irule4005-racy-static-cross-event.md](contracts/irule4005-racy-static-cross-event.md)
  — the IRULE4005 racy `static::` cross-event contract.
- [issue-report.md](contracts/issue-report.md) — the issue report's one
  builder, its bundle schema, the load-tree edges and outcomes, redaction,
  and how `tcl report --replay` rebuilds a workspace.
- [lexing.md](contracts/lexing.md) — token and range fidelity rules.
- [lsp-proposal-diagnostics.md](contracts/lsp-proposal-diagnostics.md) — the isolated source-proposal diagnostic protocol and its boundary from checked edits.
- [lsp-diagnostics-publication.md](contracts/lsp-diagnostics-publication.md) —
  the LSP diagnostics publication and suppression model.
- [lsp-feature-providers.md](contracts/lsp-feature-providers.md) — the
  non-diagnostics LSP provider contracts and their failure modes.
- [naming-consumer-matrix.md](contracts/naming-consumer-matrix.md) — shared naming interfaces, consumer purposes and bounded appliance evidence.
- [lsp-source-store.md](contracts/lsp-source-store.md) — the `SourceStore`
  seam every closed file reaches the server through, why `NativeStore` stays
  a literal `std::fs` delegation, the virtual `.tclspec` mount a browser host
  upserts packs under, and the host message contract.
- [lsp-transport-liveness.md](contracts/lsp-transport-liveness.md) — stdin,
  handler-admission, and stdout liveness boundaries for the LSP transport.
- [namespace-model.md](contracts/namespace-model.md) — the unified namespace
  model across dialects.
- [native-procedure-compilation-custody.md](contracts/native-procedure-compilation-custody.md)
  — original procedure allocation, compiler-owner and body custody.
- [native-scalar-getters.md](contracts/native-scalar-getters.md) — original-object
  primitive getter purposes, queried C target widths, host numeric effects,
  single-probe failure rendering, and raw Boolean output.
- [original-secondary-body-analysis.md](contracts/original-secondary-body-analysis.md) —
  actual source ownership, full parser policy and shared class roster for
  conditional original child CFG/lattice facts.
- [logical-call-targets.md](contracts/logical-call-targets.md) — exact current
  declaration targets, procedure/member kind and independent member-side
  source advice across local and workspace call hierarchy consumers.
- [retained-explorer-source-views.md](contracts/retained-explorer-source-views.md) —
  actual Module source/configuration/store owners and unavailable Explorer view rendering.
- [retained-positioned-command-realm.md](contracts/retained-positioned-command-realm.md) —
  reuse of the original Module source inventory, terminal ownership refusal,
  copy-on-write and independent new-source ingress.
- [numeric-tower-and-expr-semantics.md](contracts/numeric-tower-and-expr-semantics.md)
  — the small-int → wide → bignum → double tower, and `expr` as a separate
  language with overridable `mathfunc` dispatch.
- [package-loading.md](contracts/package-loading.md) — stdlib, tcllib, Tk,
  and iRules cross-file package loading.
- [parser-and-aot-interpret-boundary.md](contracts/parser-and-aot-interpret-boundary.md)
  — the one canonical grammar, and the AOT-compile versus runtime-interpret
  boundary that `eval` / `uplevel` / `source` / `apply` / `{*}` straddle.
- [parsing.md](contracts/parsing.md) — segmentation and recovery contracts.
- [pipeline-lsp-first.md](contracts/pipeline-lsp-first.md) — pipeline layering
  for LSP use.
- [proc-arg-traits.md](contracts/proc-arg-traits.md) — proc argument trait
  inference.
- [project-layout.md](contracts/project-layout.md) — repository layout and
  dependency direction.
- [name-resolution-implementer-guide.md](compiler/name-resolution-implementer-guide.md)
  — central query contracts, consumer requirements and native regression
  test recipes.
- [original-procedure-analysis.md](compiler/original-procedure-analysis.md) — current issued-body inventory,
  readonly declaration cards, prepared CFG ownership and memo correspondence.
- [evaluated-tcl-semantics.md](compiler/evaluated-tcl-semantics.md)
  — current command, variable, execution, dialect and host-domain semantics.
- [resolved-semantic-queries.md](contracts/resolved-semantic-queries.md) — shared
  command/cell/execution owners, API usage recipes, uncertainty and dialect
  obligations, consumer inventory, and independent interpreter regression gates.
- [registry-contract-tests.md](contracts/registry-contract-tests.md) — the
  language-agnostic registry shape contract, its golden fixtures, and the
  front-end-driven tests that validate them.
- [release-and-publish.md](contracts/release-and-publish.md) — the four-layer
  build/CI/publish model, the marketplace-tokens-only-as-approval-gated-
  Environment-secrets invariant, and the release flow.
- [runtime-variable-frame-model.md](contracts/runtime-variable-frame-model.md)
  — the cell/frame/namespace resolution algorithm behind `upvar`, `global`,
  `variable`, arrays, and traces, and why locals are not slots.
- [shared-utility-contracts-rust.md](contracts/shared-utility-contracts-rust.md)
  — the workspace's shared-utility owners, the no-re-derivation rule, and the
  documented exceptions.
- [shimmer-reference-behaviour.md](contracts/shimmer-reference-behaviour.md) —
  shimmer expectations and validation strategy.
- [sslictcl-source-data.md](contracts/sslictcl-source-data.md) — the embedded
  SslicTcl source-data layout, provenance/hash schema, offline drift gate,
  and release freshness contract.
- [tank-persistent-cargo-target.md](contracts/tank-persistent-cargo-target.md)
  — safe per-registration Cargo target reuse on the trusted Tank runner:
  lock-aware cleanup, disk guard, telemetry, and hosted overflow boundaries.
- [tcloo-implementation.md](contracts/tcloo-implementation.md) — the TclOO
  class hierarchy, VM runtime, and MRO.
- [tclpkg-contracts.md](contracts/tclpkg-contracts.md) — the manifest,
  lockfile, resolver, cache, and venv contracts for `rust/tcl-pkg`, and the
  gap where the LSP integration does not exist.
- [test-tiers-and-ci-gates.md](contracts/test-tiers-and-ci-gates.md) — the
  smoke / deep / exhaustive tiers, the local gates before a push, the
  `#[ignore]` and xfail policies, and the CI redundancy contract.
- [variable-case-mismatch-suggestions.md](contracts/variable-case-mismatch-suggestions.md)
  — case-mismatch suggestion diagnostics.
- [variable-trace-dispatch-and-introspection.md](contracts/variable-trace-dispatch-and-introspection.md)
  — variable traces as re-entrant interrupts: firing order, the read/write
  error reshape, unset-error ignore, mutation independent of trace outcome,
  and live `info` / `trace` queries.
- [vm-bytecode-test-boundary.md](contracts/vm-bytecode-test-boundary.md) — VM
  and bytecode identity and fixture boundaries.
- [vm-compiled-artifact-provenance.md](contracts/vm-compiled-artifact-provenance.md)
  — the TclVM owner for assembly plus profile, command, and compile-service
  generations, and the lazy-recompile versus fail-closed invalidation rules.
- [vscode-extension.md](contracts/vscode-extension.md) — VS Code extension
  integration contracts.
- [wasm-explorer-view.md](contracts/wasm-explorer-view.md) — the JSON shape
  produced by `wasm_to_explorer_json` and consumed by the Explorer
  disassembly panel.
- [workspace-indexing.md](contracts/workspace-indexing.md) — workspace cache,
  index, and scanner contracts.
- [xdg-config.md](contracts/xdg-config.md) — XDG configuration file format
  reference.

## f5/

The BIG-IP side of the toolchain: the appliance evidence, the registry it
feeds, and the `f5` CLI.

- [bigip-appliance-confirmation.md](f5/bigip-appliance-confirmation.md)
- [bigip-irule-parser-measurements.md](f5/bigip-irule-parser-measurements.md)
  — live-appliance measurements behind the F5 model: the three BIG-IP
  contexts as one parser, the `}{` separator and brace-continuation rules,
  the disabled-command surface, the 8.4-versus-8.5 discriminators, and rule
  priority order.
- [bigip-registry-architecture.md](f5/bigip-registry-architecture.md) — the
  registry contract for BIG-IP object kinds and value specs (parse / project
  / render / references), and source-range fidelity.
- [f5-cli-architecture.md](f5/f5-cli-architecture.md) — verb registry,
  reference graph, IP-redaction model, tmsh emitter, file layout, and the
  recipe for adding a verb.
- [f5-query-engine-internals.md](f5/f5-query-engine-internals.md) — module
  layout, pipeline, invariants, edit-plan apply order, builtin registration,
  and extension points of the `f5 query` engine. The user-facing grammar and
  builtin reference is [`docs/references/f5_query/`](../references/f5_query/).
- [f5-query-renderer-contract.md](f5/f5-query-renderer-contract.md) — the
  `RendererSpec` / `BuiltinSpec` / `InputFormatSpec` catalogues behind
  `f5 q --render NAME`, their error mapping, and how to add one.
- [iruleslx-remote-methods.md](f5/iruleslx-remote-methods.md) — how an
  `ILX::call` / `ILX::notify` method word reaches the `ILXServer.addMethod`
  registration that implements it, the workspace-directory association rule,
  and the JavaScript forms that abstain.
- [xc-translation-output-contract.md](f5/xc-translation-output-contract.md) —
  the three renderings of one XC translation, the Console document shape,
  and the DNS-1035 name derivation every rendering shares.
- [sslictcl-vocabulary.md](f5/sslictcl-vocabulary.md) — the `.sslictcl`
  vocabulary-1 reference: every declaration and member, the value domains,
  the open/closed rule, the never-evaluated guarantee, the
  `(check_id, endpoint)` finding identity, and the `SSLIC1xxx` diagnostics.

## registry/

- [channel-facts.md](registry/channel-facts.md) — shared channel option grammars, driver facts and fixed callback protocols.

The dialect, package, and environment model, and the authoring surface its
declarations are written in.

- [dialect-and-package-registry-redesign.md](registry/dialect-and-package-registry-redesign.md)
  — the model as built: the four layers, the `VersionSet` algebra, range
  targeting, the SpecTcl 2.0 vocabulary and trust, the F5 evidence layer and
  probe contract, and the invariants.
- [dialect-and-package-registry-centralisation.md](registry/dialect-and-package-registry-centralisation.md)
  — the registration and resolution contract every consumer is held to, the
  gap rulings, the `tcl spec upgrade` specification, and the name-resolution
  oracle programme.
- [dialect-profile-model.md](registry/dialect-profile-model.md) — the
  interned `DialectProfile` catalogue the lexer is keyed on.
- [eda-library-packages.md](registry/eda-library-packages.md) — the EDA
  shells as base-Tcl profiles plus `required_package`-gated tool packages,
  shipped as bundled `.tclspec` packs with `environment` blocks.
- [dialects-and-libraries.md](registry/dialects-and-libraries.md) — the
  target model: fundamental dialects (tcl, jim, f5-tcl), libraries with
  compatibility over dialect and library version ranges, environments, and
  SpecTcl 3 with shims for old packs (plan items 301–307).
- [registry-split-design.md](registry/registry-split-design.md) — the
  registry as a core plus one crate per dialect and per library distribution
  (plan items 261–265). Its step designs, in `registry-split/`:
  - [01-surface-input.md](registry/registry-split/01-surface-input.md) — the
    core takes its surfaces as input (262).
  - [02-behaviour-to-surfaces.md](registry/registry-split/02-behaviour-to-surfaces.md)
    — the core's references into the Tcl surface become registrations (263).
  - [03-extract-crates.md](registry/registry-split/03-extract-crates.md) — the
    dialect and library crates and `tcl-catalogue` (264).
  - [04-dependency-hygiene.md](registry/registry-split/04-dependency-hygiene.md)
    — the gate that keeps generic crates off surface crates (265).
  - [117-native-model.md](registry/registry-split/117-native-model.md) — the
    `native_*` algorithms into `tcl-native-model`, and the evaluation move
    (117a, 117b).
  - [118-bigip-schema.md](registry/registry-split/118-bigip-schema.md) — the
    BIG-IP configuration-schema crate (118).
- [registry/spectcl-3/](registry/spectcl-3/README.md) — the consolidated
  SpecTcl 3 specification: one closed grammar, semantics, dialect grammar
  profiles, the hook rungs and ABI, consumers, the image format and Rust
  parity, the F5, SslicTcl and eBPF domains, package surfaces and taint,
  tooling and migration, open decisions, and the plan crosswalk (items
  400–479). It supersedes the step designs below in detail.
- The dialect and library model's step designs, in `registry/model/`:
  - [301-dialects.md](registry/model/301-dialects.md) — three families,
    F5 releases and builds, selectable Jim builds (301).
  - [302-libraries.md](registry/model/302-libraries.md) — version trains,
    compatibility rows and one `Availability` per command (302).
  - [303-environments.md](registry/model/303-environments.md) — environments
    as data, with one alias table (303).
  - [304-f5-libraries.md](registry/model/304-f5-libraries.md) — iRules, iApps
    and tmsh as libraries on f5-tcl (304).
  - [305-spectcl-3.md](registry/model/305-spectcl-3.md) — SpecTcl 3, a
    declarative pack language with shims for 1.x and 2.x (305).
  - [306-expect-spike.md](registry/model/306-expect-spike.md) — the
    libraries-as-data spike on Expect (306).
  - [307-libraries-as-data.md](registry/model/307-libraries-as-data.md) —
    shipped libraries as SpecTcl-sourced images (307).
  - [308-positioned-context.md](registry/model/308-positioned-context.md) —
    one positioned library and dialect query (308).
  - [309-310-migration-and-authoring.md](registry/model/309-310-migration-and-authoring.md)
    — upgrading user packs to SpecTcl 3, and authoring tools that emit 3
    (309, 310).
  - [313-consumer-hooks.md](registry/model/313-consumer-hooks.md) — SpecTcl
    facts and hooks for the optimiser, minifier, formatter, VM and runtime
    (313).
  - [319-consumer-migration.md](registry/model/319-consumer-migration.md) —
    moving every tooling consumer onto SpecTcl facts and hooks, and the
    consumer-purity gate (319–330).
  - [331-library-dependencies.md](registry/model/331-library-dependencies.md)
    — library-to-library dependencies in SpecTcl 3 and the registry (331).
  - [332-rust-spectcl-parity.md](registry/model/332-rust-spectcl-parity.md) —
    keeping Rust specs and SpecTcl 3 packs on par (332).
  - [333-spectcl-3-gap-analysis.md](registry/model/333-spectcl-3-gap-analysis.md)
    — the gaps SpecTcl 3 must close for every consumer (333).
  - [334-spectcl-codegen-vm-runtime.md](registry/model/334-spectcl-codegen-vm-runtime.md)
    — SpecTcl facts for codegen, the VM and the runtime (334).
  - [335-spectcl-source-tools.md](registry/model/335-spectcl-source-tools.md)
    — SpecTcl for the formatter, minifier, optimiser and refactors (335).
  - [350-spectcl-across-dialects.md](registry/model/350-spectcl-across-dialects.md)
    — SpecTcl 3 across C Tcl, Jim and f5-tcl (350).
  - [360-spectcl-f5-integration.md](registry/model/360-spectcl-f5-integration.md)
    — iRules events, profiles, the connection graph and the test framework
    from SpecTcl facts (360).
  - [361-spectcl-f5-iapps-tmsh.md](registry/model/361-spectcl-f5-iapps-tmsh.md)
    — iApps, tmsh and one symbolic config graph (361).
  - [365-spectcl-sslictcl.md](registry/model/365-spectcl-sslictcl.md) —
    SslicTcl as one SpecTcl 3 pack plus data documents (365).
  - [370-dialect-grammars.md](registry/model/370-dialect-grammars.md) —
    grammar profiles that configure every lexer and parser per dialect (370).
  - [380-spectcl-ebpf.md](registry/model/380-spectcl-ebpf.md) — the eBPF
    backend's vocabulary and kernel facts as libraries (380).
  - [390-package-surfaces.md](registry/model/390-package-surfaces.md) —
    handle types, error codes, result shapes, embedded-language ranges,
    migrations, callbacks and other package-user surfaces (390).
  - [391-handle-types.md](registry/model/391-handle-types.md) — typed
    handles of any kind, their producers, consumers, lifetimes and analyser
    tracking (391).
  - [392-error-codes.md](registry/model/392-error-codes.md) — typed error
    codes: what commands and procs raise, and what `catch` and `try` hold
    (392).
  - [393-taint.md](registry/model/393-taint.md) — taint as SpecTcl 3
    content: open colours, origins, typed sinks, sanitisers, validators,
    summaries, and a run-time taint mode for the VM and runtime (393).
- [spec-packs.md](registry/spec-packs.md) — SpecTcl: the loader, discovery
  tiers, hook host, compatibility policy, version ranges, and the 2.0
  authoring rules and `environment` / `include from` vocabulary.
- [spectcl-compiled-surface-plan.md](registry/spectcl-compiled-surface-plan.md)
  — the measured cost of SpecTcl surfaces, packs and hooks against native
  specs, and the plan for a compiled surface, lazy packs and one warm hook
  VM.
- [special-variable-registry.md](registry/special-variable-registry.md) — the
  dialect-versioned registry of interpreter-provided special variables
  (`auto_path`, `env`, `tcl_platform`, iRules `static::`) and its analyser,
  taint, side-effect, and hover consumers.

## runtime/

- [native-variable-access.md](runtime/native-variable-access.md) — original variable arguments, current frame/storage and independent read/write protocols.
- [original-command-arguments.md](runtime/original-command-arguments.md) — authentic argument origins and checked command consumers.
- [original-container-indices.md](runtime/original-container-indices.md) — retained list/dict index operands and current container ownership.

The Tcl runtime: object model, namespaces, commands, the C surface it
exports, and the ladder toward C tcltest parity.

- [backend-constraints.md](runtime/backend-constraints.md) — the
  `tcl_platform` backend-introspection schema and the loadable overlay that
  skips upstream tests a wasm / WASI / eBPF build cannot run.
- [c-api-ownership-contract.md](runtime/c-api-ownership-contract.md) — the C
  Tcl API the runtime ships (`tcl.h` / `tclOO.h` / `tclTomMath.h`) and the
  refcount-ownership and error-return contract every exported entry point
  honours.
- [c-extension-abi.md](runtime/c-extension-abi.md) — the C-Tcl-extension →
  WASM ABI for compiling and linking an unmodified C extension against the
  runtime. A contract; nothing in the tree implements it yet.
- [c-extension-shim.md](runtime/c-extension-shim.md) — the `tcl-cshim` shim:
  the trust model for shimmed native code, `Tcl_Obj` to structured-value
  marshalling, the `_Init` registration story, and the C API subset it
  covers.
- [channel-io.md](runtime/channel-io.md) — how the two engines read channels
  through one shared owner, what they lack, and which Tcl 9.0.5 channel fixes
  reach them.
- [child-interp.md](runtime/child-interp.md) — child-interpreter primitives,
  the `Interp` handle and per-interp hidden table, `with_child` as the
  re-entrancy guard for nested eval, and the compiler's conservative
  proc-index flush.
- [command-introspection.md](runtime/command-introspection.md) — the
  interpreter-wide hidden-commands table, `interp hide` / `expose` /
  `invokehidden` semantics and C's observable check order, and the
  `info commands` / `info procs` / `namespace which -command` walkers.
- [debug-and-release-validation.md](runtime/debug-and-release-validation.md) —
  which per-operation currency re-proofs run only in debug builds, and what
  release builds keep.
- [family-b-routing.md](runtime/family-b-routing.md) — the Family-B contract
  across both runtimes: which command families are lifted to shared cores,
  and the boundaries where a command cannot be a shared body.
- [memory-management.md](runtime/memory-management.md) — TclObj refcount
  discipline, `OBJ_STR_CAP` ownership, the deferred-free queue, parse-cache
  invalidation, and the bump-allocator → libc-malloc routing rationale.
- [namespace-tree.md](runtime/namespace-tree.md) — the namespace tree (root,
  child links, per-namespace command / variable / path tables) modelled on
  Tcl 9's `Namespace` struct.
- [naming-owners.md](runtime/naming-owners.md) — which shared naming owner
  each runtime and VM consumer asks for namespaces, commands and variables, the
  C variable-failure rules those owners apply, and the NUL storage gap.
- [proc-call-and-stack-traces.md](runtime/proc-call-and-stack-traces.md) —
  the proc call protocol: argument binding, exception propagation, and
  `-errorinfo` / `-errorcode` stack-trace assembly across the call stack.
- [procedure-body-activation.md](runtime/procedure-body-activation.md) —
  original procedure source, deferred body preparation, native activation
  ordering, and compiled-cache versus Script execution ownership.
- [refcount-contract.md](runtime/refcount-contract.md) — ownership categories
  for every WASM-exported runtime function (callee-takes / caller-keeps /
  borrow), the linter that enforces them, and the decision rules for new
  exports.
- [rename-alias.md](runtime/rename-alias.md) — layout and flow for `rename`
  and single-interp `interp alias`: the `Command` enum, the dispatch
  trampoline, the `TclPreventAliasLoop` gate, the occupied-destination
  refusal, and proc re-homing across a cross-namespace rename.
- [rust-regex-port.md](runtime/rust-regex-port.md) — the `tcl-regex` crate: a
  pure-Rust port of Tcl 9's Henry-Spencer ARE engine, and the `reg.test`
  corpus that validates it.
- [rust-vm-tier-parity.md](runtime/rust-vm-tier-parity.md) — the Rust
  bytecode VM's tcltest parity scoreboard against C Tcl 9.
- [tcl-conformance-harness.md](runtime/tcl-conformance-harness.md) — the
  shared C Tcl oracle and source-discovery contract, and the focused-versus-
  full tcltest execution model.
- [tcl-test-tiers.md](runtime/tcl-test-tiers.md) — the capability ladder
  (parsing → interpretation → fundamentals → control flow → I/O → platform
  features) that orders the work toward C tcltest parity.
- [tclvm-opcode-status.md](runtime/tclvm-opcode-status.md) — C Tcl 9.0
  bytecode instruction coverage for the TclVM.
- [trace-implementation.md](runtime/trace-implementation.md) — the
  `trace add variable` no-op gap and the per-`Var` TraceList design that
  closes it.

## rust/

How the native workspace is laid out, the rules a change to it is measured
against, and how it stays fast under an editor's keystroke load.

- [current-architecture.md](rust/current-architecture.md) — the crate graph
  as it stands: who owns what, the dependency direction that must not be
  violated, and the runtime shape of the native LSP server.
- [engineering-guide.md](rust/engineering-guide.md) — the rules every change
  under `rust/` is held to: C Tcl 9.0.4 as the reference standard,
  time-to-first-tokens, the ratified library and data-structure choices, and
  crate layering.
- [incremental-analysis.md](rust/incremental-analysis.md) — the per-item walk
  with cascade invalidation behind incremental analysis.
- [lsp-performance.md](rust/lsp-performance.md) — native LSP performance:
  results, optimisations, and how to measure.
- [lsp-runtime-and-transports.md](rust/lsp-runtime-and-transports.md) — the
  one protocol core and its three drivers: the `rt.rs` seam's native /
  browser / wasi arms, what each host owes them, the WASI stdin driver, and
  how the WASI module ships.
- [salsa-interned-gc.md](rust/salsa-interned-gc.md) — the interned garbage
  collector that keeps the per-keystroke interned keys in `tcl-db`
  bounded, the two ways to disable it by accident, and the guardrails that
  pin it.
- [target-architecture.md](rust/target-architecture.md) — superseded in part
  (26 November 2026): the parse-side direction (zero-copy, single parse, one
  CST) and MVCC still stand; the crate layout and caching are now
  [crate-split-design.md](compiler/crate-split-design.md),
  [14-caching.md](compiler/crate-split/14-caching.md) and
  [workspace/overview.md](workspace/overview.md).
- [workspace-index-persistence.md](rust/workspace-index-persistence.md) — the
  planned redb databases that carry index facts across server restarts
  (#2559): one per library, shared machine-wide, and one per workspace; the
  database structure, sharing between dialects and versions, the validity
  key, restore and replay, the tooling, and the measurements behind them.

## tclpkg/

The Rust package manager for Tcl.

- [architecture.md](tclpkg/architecture.md) — architecture overview,
  contracts, file-path anchors, and test anchors.
- [security.md](tclpkg/security.md) — sandboxing (the `tcl-sandbox` crate),
  operator hooks, and the layered, admin-lockable policy, with the
  supply-chain threat model that drives it.

## workspace/

The target layers for the whole workspace, beside the compiler and registry
splits (plan items 288–295 and 314–318).

- [overview.md](workspace/overview.md) — every crate's layer, the dependency
  rules, how analysis and facts reach the consumers, and the rank gate that
  enforces them.
- [288-spectcl-edge.md](workspace/288-spectcl-edge.md) — the
  `tcl-spectcl` → `tcl-lsp-core` edge removed through `tcl-source-store`.
- [289-lsp-core.md](workspace/289-lsp-core.md) — `tcl-lsp-core` into eleven
  `tcl-ide-*` feature crates and two domain adapters.
- [290-lsp-server.md](workspace/290-lsp-server.md) — `tcl-lsp-server` into a
  session crate, handler crates and the transport.
- [293-mcp.md](workspace/293-mcp.md) — `tcl-mcp` off the CLIs.
- [294-explorer.md](workspace/294-explorer.md) — `tcl-explorer`'s
  dependencies.
- [295-hub-crates.md](workspace/295-hub-crates.md) — the top and low hub
  crates, and how each stops being one.

## build-time/

Build and iteration cost: the measurements and the levers beside the crate
splits.

- [259-worktree-cost.md](build-time/259-worktree-cost.md) — the script that
  measures what an isolated edit costs a worktree (item 259).
- [260-shared-cache.md](build-time/260-shared-cache.md) — a compiler cache
  shared across worktrees, and what sccache v0.18.0 can share (260).
- [269-272-dev-dependency-cascades.md](build-time/269-272-dev-dependency-cascades.md)
  — the other crates' dev-dependency cascades, step 0b–0e (269–272).
- [291-vm.md](build-time/291-vm.md) — `tcl-vm` after the native-model crate
  (291).
- [292-codegen.md](build-time/292-codegen.md) — `tcl-codegen` after the
  compiler split, with the emitter and driver split still an owner decision
  (292).
- [296-300-build-levers.md](build-time/296-300-build-levers.md) — feature
  variants, profiles, `xtask`'s engines, build scripts and generated tables
  (296–300).

## templates/

Starting shapes for a new design document.

- [templates/README.md](templates/README.md) — the templates (contract,
  reference, ownership matrix), what a design doc looks like here, and the
  checklist to run before merging one.

## spec-dsl-examples/

Worked `.tclspec` examples that exercise the SpecTcl DSL against real command
surfaces.

- [spec-dsl-examples/README.md](spec-dsl-examples/README.md) — the example
  index, and what each ported surface taught about the DSL.
- [tricky-surfaces.md](spec-dsl-examples/tricky-surfaces.md) — the acceptance
  rubric: the tricky Tcl surfaces (operator aliasing, TclOO corners,
  real-world options, paired tails, hooks) each example is ticked against.

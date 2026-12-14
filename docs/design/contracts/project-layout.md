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
| `tcl-lexer`, `tcl-syntax` | Tcl lexer + lossless concrete syntax tree (red-green). |
| `tcl-compiler` | Tcl pipeline — IR, lowering, CFG, SSA, passes, optimiser, codegen, WASM emitter, compiler-internal analyses (taint, var-escape, interprocedural). |
| `tcl-registry` | Command / dialect registry (per-command specs, arity, subcommands, arg-roles) + canonical dialect detection. |
| `tcl-bytecode`, `tcl-runtime-api`, `tcl-cmd-core`, `tcl-vm`, `tcl-vm-cli` | Bytecode model, runtime API, per-command runtime, the bytecode VM, and its `tclvm` CLI. |
| `tcl-engine-api`, `tcl-engine-tclvm`, `tcl-engine-wasm`, `tcl-cshim` | The engine-neutral Tcl extension interface, the `tcl-vm` engine behind it, the runtime compiled to `wasm32` as an engine under wasmtime (with the C extensions built for it), and the C Tcl extension shim over it. |
| `tcl-spectcl`, `tcl-spec-hooks`, `tcl-spec-studio` | SpecTcl runtime pack support (`.tclspec` loader, pack discovery, compiled-pack cache, registry insertion), the sandboxed hook host, and the spec-studio field schema / draft model / renderers behind the web UI. |
| `tcl-regex` | Tcl regex engine port. |
| `tcl-bigip-query` ([f5q-rs](https://github.com/bitwisecook/f5q-rs)) | The f5-query DSL engine. Configuration types, parsing and offline I/O come from [bigip-conf-rs](https://github.com/bitwisecook/bigip-conf-rs). |
| `tcl-irules`, `f5-xc`, `tcl-diagram` | iRules metadata + analysis, the iRules → F5 Distributed Cloud translator, and the LSP-independent structural / control-flow diagram extractor. |
| `tcl-lsp-core`, `tcl-lsp-db` | Pure LSP feature providers (folding, symbols, diagnostics projection, …) + the LSP-side doc/registry DB. |
| `tcl-cache` | Native redb storage, integrity, executable authentication, recovery, and retention shared by the LSP, SpecTcl, and TclVM. |
| `tcl-lsp-server` | Native LSP server binary (`tcl-lsp-server`), on `tower-lsp-server` 0.23. |
| `tcl-cli`, `tcl-cli-support` | The unified `tcl` CLI binary + shared CLI plumbing. |
| `tcl-bigip-rest` ([bigip-control-rs](https://github.com/bitwisecook/bigip-control-rs)) | Native BIG-IP integration with an iControl REST client, managed appliance workflows and estate coordination. [Design](../f5/bigip-rest-workspace-sync.md). |
| `tcl-mcp` | Native MCP server binary (`tcl-mcp`) — the tool surface Claude skills / Codex call. |
| `tcl-explorer` | Compiler-explorer verbs behind `tcl explore` (and the embedded web GUI's `tcl explore --serve`). |
| `tcl-pkg`, `tcl-debugger`, `tcl-fuzz`, `tcl-irule-test`, `tcl-sandbox`, `tcl-host-native` | Tcl package manager, interactive debugger, differential fuzzer, iRule-test framework, sandbox, and native host bridge. |
| `tcl-pkg-model` | The `tclpkg` data model — manifest, lockfile, versions, errors, and a package's dependency tier. Split from `tcl-pkg` because the pack loader (`tcl-spectcl`) reads it and must not depend on the package manager, whose network, archive and sandbox code does not build for the browser hosts. `tcl-pkg` re-exports its modules. |
| `tcl-sslictcl` | SslicTcl — declarative offline TLS configuration, certificate, trust, and assessment model. |
| `tcl-test-support` | Shared tclsh discovery and source-tree location for the conformance suites. |
| `bpf-tcl`, `bpf-tcl-ir`, `bpf-tcl-codegen` | Experimental Tcl→BPF backend. |
| `xtask` | Build / codegen / check-gate runner (`cargo xtask …`) — editor-settings and catalogue generation, DiagCode-table drift checks, docs index-link validation. |

| Project | Owns | Integration |
| --- | --- | --- |
| [bigip-conf-rs](https://github.com/bitwisecook/bigip-conf-rs) | Configuration validation, transformation, SCF/UCS/QKView I/O and SecureVault | Re-exports the tree types for control, F5Q, the report and tcl-lsp. |
| [bigip-conf-tree-rs](https://github.com/bitwisecook/bigip-conf-tree-rs) | Typed BIG-IP configuration, parsing, object references and configured profile stacks | Uses Tcl lexer and registry libraries at a pinned pre-split revision. |
| [bigip-control-rs](https://github.com/bitwisecook/bigip-control-rs) | iControl REST, tmsh and SSH connections, managed appliance adapter, estate and application orchestration | Uses the configuration model and supplies the managed adapter F5Q uses for device operations. |
| [f5q-rs](https://github.com/bitwisecook/f5q-rs) | Query engine, CLI, CLI CI and release assets | The CLI uses the configuration and control crates and Tcl analysis. The LSP uses the query engine for **Rename Partition**, Tcl MCP embeds the offline flow explanation API, and the VS Code profiler invokes the installed CLI. |
| [bigip-report](https://github.com/bitwisecook/bigip-report) | Native, Python and browser report, report CI, release assets and Pages | Uses the configuration model, F5Q engine, and Tcl source analysis and diagrams. |
| [tcl-lsp](https://github.com/bitwisecook/tcl-lsp) | Tcl toolchain, editor integrations and the BIG-IP language features for iRules, iApps, iCall and configuration files | Builds and releases `tcl`, `tcl-lsp-server` and `tcl-mcp`. |

Run `make ensure-bigip-control-rs` before running Cargo to fetch the pinned
BIG-IP libraries, including the configuration tree. Standalone F5Q builds use pinned Tcl support
crates. Editor builds resolve those shared Tcl types from the local workspace.
[Dependency setup](../../../bindings/bigip/README.md#rust-dependency-source)

Outside the Cargo workspace:

| Path | Role |
|------|------|
| `editors/` | Editor integrations — VS Code (TypeScript), Zed (Rust cdylib), JetBrains (Kotlin), plus Neovim / Emacs / Helix / Sublime configs. |
| `runtime/rust/` | Rust-compiled WASM runtime (crate `tcl-runtime`) the compiler's WASM codegen targets. |
| `rust/*-wasm`, `rust/tcl-lsp-server-wasi`, `rust/zed-query-check` | Crates named in `[workspace] exclude` — the wasm32 cdylib facades (`tcl-explorer-wasm`, `tcl-spec-studio-wasm`, `tcl-lsp-server-wasm`, `tcl-vm-wasm`, `bigip-query-wasm`), the WASI LSP transport, the tree-sitter grammar gate.  Their generated glue needs `unsafe`, which the workspace `unsafe_code = "forbid"` lint bans; each has its own `make` target. |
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
2. **The compiler stack stays below the analyser-and-up stack.**
   `tcl-lexer`, `tcl-syntax`, `tcl-compiler`, and `tcl-registry` do not
   depend on `tcl-lsp-core`, `tcl-lsp-server`, or the CLI/MCP crates.
3. **The registry is data.**  Dialect spec packs live in `tcl-registry`;
   they describe commands (arity, subcommands, arg-roles) and are
   reload-safe — they do not reach into compiler internals such as
   codegen or the optimiser.
4. **LSP feature logic lives in `tcl-lsp-core`; transport lives in
   `tcl-lsp-server`.**  Feature providers are pure and reusable; the
   server crate owns the `tower-lsp-server` wiring and the `ServerCapabilities`
   advertised during `initialize`.

   One crate reaches *up* into `tcl-lsp-core` deliberately: `tcl-spectcl`,
   for `tcl_lsp_core::vfs::SourceStore` alone.  That trait is the single
   seam every closed file the server reads comes through, and `.tclspec`
   discovery is one of those readers, so a browser host that supplies bytes
   instead of a filesystem loads packs from them.  `tcl-lsp-core` is the
   lowest crate that can hold the trait *and* both implementations
   undivided — `tcl-core-types` is `#![no_std]`, and `tcl-platform` bans
   syscalls by charter and already owns the host-filesystem trait.  See
   [lsp-source-store.md](lsp-source-store.md), "Where the trait lives, and
   why".  The edge introduces no cycle, and it is the only reason
   `tcl-spectcl` may name anything in the LSP layer.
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

## When you add a new module

- New parsing / analysis passes must expose stable, reusable facts.  Put
  them in the crate that matches what the code does, not where the caller
  lives (registry facts → `tcl-registry`; compiler passes →
  `tcl-compiler`; LSP feature glue → `tcl-lsp-core`).
- Editor- or transport-specific adaptation belongs in `tcl-lsp-server`
  (or the editor package), not in `tcl-lsp-core` or `tcl-compiler`.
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

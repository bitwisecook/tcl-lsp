# Item 480: `FactView` and `HookDispatch` in the registry core

**[in progress]** Started 2 December 2026 from base `aa7cb37fa3` (`origin/work`). The design is [integration § 1](../../../../design/compiler/compiler-analyser-spectcl-integration.md#the-interface) and step INT-a in its [§ 10](../../../../design/compiler/compiler-analyser-spectcl-integration.md#10-proposed-plan-steps).

Done when (plan item 480):

1. `tcl-compiler` and the crates that replace it read `CommandRegistry` only through `FactView` adapters, and `FactView::command` returns `SpecRef<'g>`.
2. Hooks are dispatched through one table.
3. `rg 'install_host|install_extension_host' rust` finds callers only in entry points.

## Survey at base

### `CommandRegistry` in the compiler

`rg -c CommandRegistry rust/tcl-compiler/src`: 2,754 lines in 521 files. Of the 2,798 mentions, 2,191 are a borrowed type (`&CommandRegistry` in a signature or field) and 53 name an associated item (`CommandRegistry::build_default` 9, the rest static helpers such as `variable_write_projection_for_selected_source`). The compiler calls about 120 distinct registry methods; the heaviest are `get`, `snapshot`, `profile`, `arg_indices_for_role`, `own_surface_query`, `alias_frame`, `invocation` and `get_for_surface`. Owning fields are rare: `lowering/configuration.rs` keeps an `Arc<CommandRegistry>`, and 20 sites compare a body input's context registry by address (`std::ptr::eq`).

No crate split from `tcl-compiler` so far (`tcl-source`, `tcl-names`, `tcl-native-model`) names `CommandRegistry`. `tcl-codegen` (97 lines, 21 files) and `tcl-lsp-core` (285 lines, 64 files) are consumers, not successors.

By top-level module (lines, files):

| Module | Lines | Files |
|---|---|---|
| `command_binding` | 557 | 121 |
| `registry_invocation` | 322 | 52 |
| `analyser` | 187 | 63 |
| `ssa` | 138 | 16 |
| `taint` | 109 | 21 |
| `cfg_builder` | 108 | 17 |
| `optimiser` | 100 | 18 |
| `compilation_unit` | 90 | 16 |
| `variable_bindings` | 89 | 9 |
| `var_resolve` | 84 | 12 |
| `var_escape` | 57 | 8 |
| `lowering` | 49 | 10 |
| `interprocedural` | 48 | 15 |
| `place_bridge` | 43 | 2 |
| `sccp` | 42 | 9 |
| `object_types` | 40 | 6 |
| `ir_helpers` | 35 | 5 |
| `value_transfer` | 31 | 8 |
| `shimmer` | 29 | 7 |
| `ir` | 29 | 5 |
| the rest | 567 lines in 62 smaller modules | |

### Host installation

`rg 'install_host|install_extension_host' rust runtime --type rust` at base, by kind:

| Site | Kind |
|---|---|
| `tcl-registry/src/pack_hooks/host_installation.rs`, `extension_host.rs`, `pack_hooks.rs` | definitions, their re-export and doc links |
| `tcl-spectcl/src/hooks/owned_evaluator.rs:430` | **library call**: the owned evaluator installs its receiver inside its constructor |
| `tcl-spec-hooks/src/lib.rs:65` | a doc comment showing the entry-point pattern |
| `tcl-vm/src/interp/bootstrap.rs` (`install_host_bootstrap_array`), `runtime/rust/src/engine.rs` (a local `fn install_host`) | name matches, not pack or extension hosts |
| unit tests: `tcl-registry` `pack_hooks/tests.rs` (17), `value_transfer/declared.rs` (2), `extension_host.rs` (1), `tcl-spectcl` `owned_evaluator.rs` tests (2) | test harnesses |
| `-it` test crates: `tcl-spectcl-it` (11), `tcl-spec-hooks-it` (5), `tcl-compiler-it` (1), `tcl-engine-wasm/tests` (2) | test harnesses |

The lazy installer (`pack_hooks::set_installer`, `set_pending_host`) and `install_plan_host` are called from `tcl-spectcl/src/hooks.rs`, behind the entry points' own `tcl_spectcl::hooks` set-up call.

An entry point here is a binary or WASM host, a test harness (a `#[test]` function or an `-it` crate is its own entry), or the root closure of a thread a crate spawns and owns.

### Hook dispatch at base

- **Rung 5 and rung 4** (tabulated answer, then the thread's host) are one function, `pack_hooks::dispatch`, which every pack thunk and `value_transfer::declared` call.
- **Rung 3** (the native table) is read through `SurfaceSet::native_hook` on the installed set: by the loader (`tcl-spectcl` `loader/command.rs`, `loader/semantics.rs`, `loader/block_descriptors.rs`), by the core (`definer.rs:275`, `native_jim_info.rs:32`) and by the compiler (`analyser/oo/snit.rs:242`).
- The compiler reads the thread's evaluator generation directly in four places (`value_transfer/context_key.rs`, `compilation_unit/module_lowering_memo.rs`, `compilation_unit/optimiser_source_owner.rs`, `site_claims.rs`).

## API shape taken from the design

A new core module, `tcl_registry::facts`:

- `FactView<'g>`: `Copy`, two words. Today it is an adapter over `&'g CommandRegistry` (the registry already is one dialect's facet selection); the generation and `FacetSelection` of the design replace that field later without changing its users. `CommandRegistry::facts()` and `FactView::over(&registry)` build one. Its methods are the read surface the compiler uses, each delegating to the registry; there is no `Deref` to `CommandRegistry` and no public accessor for the registry, so the method list is the contract the generation-backed view must keep.
- `FactView::command(name) -> Option<SpecRef<'g>>`. `SpecRef<'g>` is `Copy` and today wraps the installed `&CommandSpec`; it dereferences to `CommandSpec`, the owned form, until item 406 backs it with an image. The design's `CommandKey` argument waits for that item: today's lookup key is the command name.
- `FactView::hooks() -> HookDispatch<'g>`. `HookDispatch::answer(slot, call)` tries the tabulated answer (rung 5) and then the host (rung 4), and otherwise abstains; `HookDispatch::native(id, family)` reads the native table (rung 3); `HookDispatch::evaluator_generation()` names the host. The host is the thread's until the generation carries one; a dispatch built with `HookDispatch::with_host` uses the given host instead.
- `pack_hooks::dispatch`, `SurfaceSet::native_hook` callers and the compiler's generation reads route through `HookDispatch`.

The existing `value_transfer::FactView` (an operand fact) keeps its name; the compiler's value-transfer modules import the new type as `facts::FactView` where both meet.

## Work packages

| Package | What | State |
|---|---|---|
| P0 | This survey | done |
| P1 | `tcl_registry::facts`: `FactView`, `SpecRef`, `HookDispatch`, with contract tests in `tcl-registry-it` (`it_5/fact_view.rs`) | done |
| P2 | One dispatch table: `pack_hooks::dispatch`, the native-table readers and the compiler's generation reads go through `HookDispatch` | done: `pack_hooks::dispatch` is crate-private, and the thunks, `value_transfer::declared`, the owned evaluator, the loader's three `-native` lookups, `definer`, `native_jim_info`, the compiler's snit grammar and its four generation reads call `HookDispatch` |
| P3 | The compiler takes `FactView` everywhere; `CommandRegistry` stays only where a registry is built or adapted | |
| P4 | Callers of the compiler (`tcl-codegen`, `tcl-lsp-core`, the `-it` crates and the rest) adapt with `registry.facts()` | |
| P5 | Host installation: the owned evaluator's receiver is installed by its thread's root closure; the two name matches are renamed | |
| P6 | Close-out: clippy, `make xtask-gates`, `-it` failure sets against base, plan and design state | |

## Risks

- **Size.** P3 and P4 touch every file above; they are mechanical (a type substitution and a call-site adapter), done by script and checked by the compiler. Item 264's close-out is editing surface crates at the same time; `origin/work` is merged after each package.
- **Pointer identity.** The 20 `std::ptr::eq` sites compare a body input's registry by address; `FactView::is_over` keeps that comparison explicit.
- **Name clash** with `value_transfer::FactView` in the compiler's value-transfer modules (handled by path).
- **Performance.** A view is two pointers passed by value; release LTO inlines the delegations. No measurement is planned in this item.
- **Item 259's rebuild sets.** The design asks for them under INT-b (481), not INT-a; this item does not change which crates a fact edit rebuilds, and records that.

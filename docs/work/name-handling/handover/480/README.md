# Item 480: `FactView` and `HookDispatch` in the registry core

**[in progress]** (paused 3 December 2026 at the owner's request; see [Where it stopped](#where-it-stopped)) Started 2 December 2026 from base `aa7cb37fa3` (`origin/work`). The design is [integration § 1](../../../../design/compiler/compiler-analyser-spectcl-integration.md#the-interface) and step INT-a in its [§ 10](../../../../design/compiler/compiler-analyser-spectcl-integration.md#10-proposed-plan-steps).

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

- `FactView<'g>`: `Copy`, one reference wide. Today it is an adapter over `&'g CommandRegistry` (the registry already is one dialect's facet selection); the generation and `FacetSelection` of the design replace that field later without changing its users. `CommandRegistry::facts()`, `FactView::over(&registry)` and `From<&CommandRegistry>` build one. Its methods (`facts/reads.rs`) are the read surface the compiler uses, each delegating to the registry; there is no `Deref` to `CommandRegistry`, and the only way back to the registry is the crate-private `registry()`, which the core's own free functions use. The method list is the contract the generation-backed view must keep.
- `FactView::command(name) -> Option<SpecRef<'g>>`. `SpecRef<'g>` is `Copy`, wraps the installed `&CommandSpec`, compares by address, and dereferences to `CommandSpec`, the owned form, until item 406 backs it with an image. The design's `CommandKey` argument waits for that item: today's lookup key is the command name.
- `FactView::same_facts` and `FactView::is_over` replace the `std::ptr::eq` comparisons of registries.
- `HookDispatch<'g>`, from `FactView::hooks()`, `HookDispatch::thread()` (abstains on a thread with no installed surfaces) or `HookDispatch::installed()` (panics there, as `tcl_registry::installed()` does). `answer(slot, call)` tries the tabulated answer (rung 5) and then the thread's host (rung 4), and otherwise abstains; `native(id, family)` and `native_ids(family)` read the native table (rung 3); `evaluator_generation()` and `slot_available(slot)` name and probe the host. The host is the thread's until the generation carries one.
- `pack_hooks::dispatch` is crate-private; its callers, the `SurfaceSet::native_hook` callers and the compiler's generation reads route through `HookDispatch`.

The existing `value_transfer::FactView` (an operand fact) keeps its name; the compiler's value-transfer modules import the new type as `facts::FactView` where both meet.

## Work packages

| Package | What | State |
|---|---|---|
| P0 | This survey | done |
| P1 | `tcl_registry::facts`: `FactView`, `SpecRef`, `HookDispatch`, with contract tests in `tcl-registry-it` (`it_5/fact_view.rs`) | done |
| P2 | One dispatch table: `pack_hooks::dispatch`, the native-table readers and the compiler's generation reads go through `HookDispatch` | done: `pack_hooks::dispatch` is crate-private, and the thunks, `value_transfer::declared`, the owned evaluator, the loader's three `-native` lookups, `definer`, `native_jim_info`, the compiler's snit grammar and its four generation reads call `HookDispatch` |
| P3 | The compiler takes `FactView` everywhere; `CommandRegistry` stays only where a registry is built or adapted | done (`ddf8c48375`): every borrowed `&CommandRegistry` in `tcl-compiler` is a `FactView<'_>`; the core's free functions the compiler calls take a view too |
| P4 | Callers of the compiler (`tcl-codegen`, `tcl-lsp-core`, the `-it` crates and the rest) adapt with `registry.facts()` | done (`ddf8c48375`, clippy follow-up `80af1dcff7`) |
| P5 | Host installation: the owned evaluator's receiver is installed by its thread's root closure; the two name matches are renamed | done (`7fd8daf87d`): the root closures pass `pack_hooks::install_host` into `OwnedApplicationEvaluator::new`; `install_host_bootstrap_array` is `bootstrap_host_array`. `runtime/rust`'s local `fn install_host` is outside `rust/`, which the `rg` names, and is left alone |
| P6 | Close-out: clippy, `make xtask-gates`, `-it` failure sets against base, plan and design state | in progress: clippy and gates done (below); the `-it` comparison and plan/design state are left |

## Risks

- **Size.** P3 and P4 touch every file above; they are mechanical (a type substitution and a call-site adapter), done by script and checked by the compiler. Item 264's close-out is editing surface crates at the same time; `origin/work` is merged after each package.
- **Pointer identity.** The 20 `std::ptr::eq` sites compare a body input's registry by address; `FactView::is_over` keeps that comparison explicit.
- **Name clash** with `value_transfer::FactView` in the compiler's value-transfer modules (handled by path).
- **Performance.** A view is two pointers passed by value; release LTO inlines the delegations. No measurement is planned in this item.
- **Item 259's rebuild sets.** The design asks for them under INT-b (481), not INT-a; this item does not change which crates a fact edit rebuilds, and records that.

## Measurements after P5

- **Direct registry reads in `tcl-compiler`.** Method: mark every `pub fn` of the `impl CommandRegistry` blocks `#[deprecated]` for one build, then count the deprecation warnings whose primary span is in `rust/tcl-compiler` (`cargo check -p tcl-compiler --all-targets`). Before P3's second pass: 253 direct reads, besides the `facts()` adapters. After P5: 0. What remains are 746 `facts()` adapters (an owned `Arc<CommandRegistry>` or `ContextRegistry::commands()` turned into a view) and 7 registry constructions (`build`/`build_default`).
- **`CommandRegistry` in `tcl-compiler/src`:** 2,754 lines in 521 files at base; 63 lines in 46 files now, all owners (`Arc` fields in `lowering/configuration.rs`, `analyser/state.rs`, `dataflow.rs`, the `Weak` in `catalogue_seed.rs`), constructions, `.map(CommandRegistry::facts)` adapters and test imports.
- **Install callers.** `rg 'install_host|install_extension_host' rust` now finds the definitions, their re-export and doc links, the doc example in `tcl-spec-hooks/src/lib.rs`, two thread root closures in `tcl-spectcl/src/hooks/owned_evaluator.rs` and `owned_application.rs`, and test harnesses only (`#[cfg(test)]` modules and `-it` crates). Base had one library call, in `OwnedApplicationEvaluator::new`.
- **Surface crates and the catalogue.** No `tcl-lib-*` or `tcl-dialect-*` file is edited. `tcl-catalogue` has one edit: two `.facts()` adapters in `tests/shipped_set.rs`, mechanical.
- **Item 259's rebuild sets.** The design asks for them under INT-b (item 481), not INT-a; this item claims no change to them and did not measure them.
- **Item 499 obligation.** About 700 test files were edited mechanically (the `.facts()` adapter, a type substitution, an import). Their tests were not audited against the owner's test rules in this item; that audit is owed under item 499 for these files. No test was deleted.

## Close-out results so far

- **Workspace clippy** (`cargo clippy --keep-going --workspace --all-targets -- -D warnings -A clippy::assert_is_empty`) and `runtime/rust`: clean for every file this item touched (fixed in `80af1dcff7`). One failure remains, `tcl-lsp-server-it/tests/workspace_diagnostics_source_public.rs:100` (`items_after_statements`), which this item did not touch and which is present at base.
- **`make xtask-gates`:** 41 of 50, the same count as before. Failing: kcs-index-links, owner-resolution, catalogue-callers, memo-type, grammar-bypass, value-transfers, registry-axes, semantics-matrix, evaluation-contexts. All of them come from item 264's file moves and other work, with one exception: owner-resolution also reported that `dispatch` had no public declaration, because P2 made `pack_hooks::dispatch` crate-private. `f7bde29451` fixed that by naming `HookDispatch::answer` in `facts.rs` in the contract row. The gate's remaining entries are 264's.
- **`-it` failure sets against base `aa7cb37fa3`:** not done yet. `tcl-compiler-it` ran to completion at HEAD `f7bde29451` with 1,577 failing tests. The list is kept outside the repository at the session's `scratchpad/i480/it/head-tcl-compiler-it.fail`; recreate it if the scratchpad is gone. Most failing binaries (`it_2` 434, `it_3` 311, and so on) need a base run before anything is attributed to this item. The `tcl-codegen-it` run was interrupted by the pause, and `tcl-vm-it` has not run.

## Where it stopped

Paused 3 December 2026 at a clean point. Every commit is pushed, and P0 to P5 are done.

Left for P6:

1. **Base worktree.** One is checked out at `aa7cb37fa3` in the session's `scratchpad/i480/base`, with `tmp` symlinked and not built yet. Run there `RUST_MIN_STACK=67108864 cargo test -p tcl-compiler-it --no-fail-fast -- --test-threads=4` with `TCL_LIBRARY` unset, then the same for `tcl-codegen-it` and `tcl-vm-it`. Run `tcl-codegen-it` and `tcl-vm-it` at HEAD too.
2. **Compare by test name.** Compare the failing sets by test name. File any failure new at HEAD as a `[designed]` plan item past 556, or fix it.
3. **Plan and design.** Set plan item 480's state, linking this handover, and the integration design's INT-a state note.
4. **Finish.** Mark 480 `[completed]` once step 2 shows no new failure. Then remove both worktrees.

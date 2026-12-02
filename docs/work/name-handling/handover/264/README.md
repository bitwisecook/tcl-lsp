# Item 264: extract the dialect and library crates and `tcl-catalogue`

**[in progress]** Work-package breakdown, 2 December 2026. Design:
[03-extract-crates](../../../../design/registry/registry-split/03-extract-crates.md).
Item 265 ([04-dependency-hygiene](../../../../design/registry/registry-split/04-dependency-hygiene.md))
comes next and is not done here; nothing below adds an edge its role table
forbids.

## Base

Base commit `75e28a6821` (`work`, 2 December 2026, after item 552 was filed).
At the base, `registry-axes --check` is the only failing xtask gate (it
predates 264a); its findings at the base are recorded under *State* and must
be the same after every package.

## Packages, in order

Each package builds on its own and is pushed before the next starts.

| # | Package | What moves | Consumers rewritten |
|---|---|---|---|
| P1 | `tcl-catalogue` and the install path | `SHIPPED` and `install()` leave the core for a new `rust/tcl-catalogue`. Each `commands::<surface>` module exports its own `SURFACE` static. The core loses `install_shipped`, the `TCL_REGISTRY_TEST_INSTALL` fallback and the `.cargo/config.toml` variable; it keeps a `cfg(test)`-only fallback over the surfaces still in its tree, for its own unit tests, which shrinks as surfaces leave and goes with the last one. `tcl-spectcl` stops assembling `SHIPPED` plus Jim: `tcl_catalogue::install_with!` builds that list at each entry point. | every entry point (normal edge), every `-it` install helper (dev edge), `runtime/rust`'s interpreter construction (a WASM host); `tcl-registry`'s integration targets and examples move to a new `tcl-registry-it`; `tcl-spectcl`'s `jim` harness and its two cost examples move to `tcl-spectcl-it`; generic crates' examples that install the shipped list move to their crate's `-it` examples |
| P2 | `tcl-lib-bpf` | `commands/bpf` | `registry-axes` and the path-bound gates learn `rust/tcl-lib-*`; the catalogue names the crate |
| P3 | `tcl-lib-argparse`, `tcl-lib-ticklecharts`, `tcl-lib-thread` | one module each | `bpf-tcl-ir` already asks the trait (step 2) |
| P4 | `tcl-lib-itcl`, `tcl-lib-spectcl`, `tcl-lib-sslictcl` | each module with its `definer/` grammar | the grammar constants' readers (`tcl-compiler` names some; they read `spec.definition_body`) |
| P5 | `tcl-lib-expect` | `commands/expect` | none expected |
| P6 | `tcl-lib-tk` | `commands/tk`, the manager rows of `tk_geometry.rs` | types stay in the core |
| P7 | `tcl-lib-iapps`, `tcl-lib-tmsh` | `commands/iapps` with `f5/iapp_metadata.rs`; the `tmsh` view as its own surface with `f5/tmsh_syntax.rs` | no BIG-IP schema edge |
| P8 | `tcl-lib-irules` | `commands/irules`, the event and profile tables, `irules_policy`'s lists, `f5/evidence.rs`'s command presence, `value_transfer/irules.rs` | no BIG-IP schema edge |
| P9 | `tcl-dialect-tcl` | `commands/tcl`, its hooks, `definer/tcloo.rs`, Tcl's data modules (`mathfunc`, `authored_math_functions`, `literal_folds`, `private_tcl_namespaces`, `channel_*`), its closed-evidence rows | the `tcl-vm`/`runtime/rust` `commands::tcl` sites, `tcl-compiler`'s `string_is_member_type`, `TclOoPropertyKind` |
| P10 | `tcl-dialect-jim` | the Rust Jim rows and `definer/jim_source_stock.rs` (the SpecTcl roster stays in `tcl-spectcl` until 251 and 281) | `NativeJim*` sites |
| P11 | stdlib, one crate per bundled library | `commands/stdlib` by library (`http`, `msgcat`, `platform`, `tcltest`, `safe`, …) | generated scaffolding |
| P12 | tcllib, one crate per package | `commands/tcllib` by package, `definer/snit.rs`, `definer/clay.rs`, `value_transfer/tcllib.rs`, the tcllib closed-evidence rows | generated scaffolding |
| P13 | close-out | `commands/` deleted; `closed_evidence`'s mechanism in the core; `retired_api_gate` retires `tcl_registry::commands::`; nextest shard map; `cfg(test)` fallback gone | docs, plan |

`tcl-dialect-f5` is not created (item 301). `tcl-catalogue` never depends on
`tcl-spectcl`. `tcl-lib-irules` and `tcl-lib-iapps` take no BIG-IP schema
edge. Hookless crates set `test = false` and `doctest = false`.

## Tests

`tcl-registry`'s registry-reading tests move with their surface: a test of
one surface's own rows goes with that surface's crate (installing it with
`tcl_registry::testing::install!` once that macro exists, or into
`tcl-registry-it` until then); a test of the core's resolver over shipped
rows goes to `tcl-registry-it`; a test of the shipped set as a whole goes to
`tcl-catalogue`'s `tests/` (decisions.md § 3). The per-test partition is
the draft [split-tests-registry-264.tsv](../../ownership/split-tests-registry-264.tsv).
A deleted test gets its reason under item 499. No visibility is widened for a
test.

## Risks

- **Visibility.** Surface modules use many `pub(crate)` core items. Moving a
  module makes those uses cross-crate; each widening is for production code
  and is listed in the package's commit.
- **Install drift.** Entry points installing different lists give different
  answers. The full-catalogue binaries install `tcl_catalogue::SHIPPED` (plus
  Jim's SpecTcl surface where they link `tcl-spectcl`) and nothing narrower.
- **The `cfg(test)` fallback.** The core's own unit tests see only the
  surfaces still in its tree, so a unit test that read a surface which has
  left fails; the package moving that surface moves the test.
- **Disk.** About 7 GB free. One cargo invocation per package for several
  crates, `CARGO_BUILD_JOBS=4`.
- **Size.** The item is several sessions of work. Each package leaves the
  tree building and the plan saying what is left.

## Method

Each library move used one script: `git mv` the module to `rust/<crate>/src` (its `mod.rs` becomes `lib.rs`), rewrite `crate::` to `tcl_registry::`, `$crate::commands::<m>::` to `$crate::` and every other `$crate::` (a core path inside a macro body, as in `commands/tk/common.rs`) to `tcl_registry::`, point `source_dir` at the new path, move a `definer/<m>.rs` grammar in as `grammar.rs` (re-exported at the crate root, its readers re-pointed), write a rows-only `Cargo.toml` (`[lib] test = false`, `doctest = false`), drop the module and its `IN_TREE` row from the core, name the crate in `tcl-catalogue` (and as a `tcl-registry-it` dev-dependency), add it to the workspace, `rust-tests-package-paths.txt`, `python-engine-package-paths.txt`, `ci.yml`'s Python path filter and an `@exclude` row of `rust-test-binary-shards.tsv` (the nextest verifier needs a lib or bin harness per package), then refresh the host lockfiles (`cargo metadata --offline` in each). The module's tests, including any `cfg(test)` module that came with it (a `test = false` crate never runs one), go to `tcl-registry-it` (`it_2::<m>_surface`), rewritten against public API where they named a private item. Then `cargo test -p tcl-registry --lib` and `-p tcl-registry-it -p tcl-catalogue` are compared with the previous package's failure set; a new failure is a core test that read the moved rows.

## How the rebuild set is measured

The done-when counts every dependency kind (owner decision 2). After a
one-line edit to an iRules spec file, `cargo check --workspace --all-targets
--message-format=json` lists the workspace packages it recompiles
(`fresh: false`); the set is compared with the allowed one (that crate,
`tcl-catalogue`, the binaries, the WASM hosts, `xtask` and the `-it` crates
that take the catalogue). The same set is cross-checked statically from
`cargo metadata` as the reverse closure over normal, build and dev edges.

## State

Gates at the base (`75e28a6821`): `cargo xtask batch` over `make xtask-gates`
list passes 49 of 50; `registry-axes --check` fails with two findings,
`rust/tcl-compiler/src/interval_bounds.rs:562` and `:563` (unwaived boolean
literal arms against a pin of 0). That is the set every package must keep.

| Package | State |
|---|---|
| P1 | done, 2 December 2026 (see plan item 264's P1 bullet). Checked: `cargo fmt --check`, `cargo check --workspace --all-targets`, `tcl-registry-it` and `tcl-catalogue` tests (failures equal the base's moved targets), the entry points' unit and integration tests (failure sets equal the base's), `bigip-query-wasm` natively. Not checked locally: the other WASM host workspaces (`tcl-vm-wasm`, `tcl-lsp-server-wasi`/`-wasm`, `tcl-explorer-wasm`, `tcl-spec-studio-wasm`, `bigip-report-gen` python/wasm); their lockfiles are refreshed and the edit is the same one-line install. |
| P2 | done, 2 December 2026: `rust/tcl-lib-bpf` (`[lib] test = false`, `doctest = false`; `@exclude`d from the nextest shard map, which needs a lib or bin harness per package). The module moved unchanged (`crate::` became `tcl_registry::`; no core item needed wider visibility). Its four tests and the two core unit tests that read BPF rows (`selected_effect_hint_controls`, and the `::next` assertion of `registry::tests::lookup::rooted_contextual_commands_do_not_fall_back_to_bare_specs`) are in `tcl-registry-it` `it_2::bpf_surface`, unchanged against the public API. `registry-axes` treats `rust/tcl-dialect-*`, `rust/tcl-lib-*` and `rust/tcl-catalogue` as the registry. Failure sets of `tcl-registry --lib`, `tcl-registry-it` and `tcl-catalogue` equal P1's; gates as at the base; workspace clippy clean in the files this item touched. |
| P3 | done, 2 December 2026: `tcl-lib-argparse`, `tcl-lib-ticklecharts`, `tcl-lib-thread`, each moved unchanged by `tools`-style extraction (no core visibility change). Their tests are in `tcl-registry-it` `it_2::{argparse,ticklecharts,thread}_surface`: argparse's through its public spec list instead of the private `spec()`; thread's `send_layout` test through the public argument contexts of `thread::send` (the private `SendLayout` is not observed). Two core unit tests that read these surfaces split: `model::declaration`'s argparse frame-effect assertion is in `argparse_surface`, and the native variable-writer census (with its `LEFT_POSSIBLY_UNSET` table) is a shipped-set test in `tcl-catalogue/tests/variable_writers.rs`. Failure sets equal P2's; gates as at the base. |
| P4 | done, 2 December 2026, in two commits. First, the named-grammar lookup (see *Decisions*): `HookTable` has a `definition_body` family, the tcl, tcllib and itcl surfaces register their grammars, `tcl-spectcl` resolves `definition_body NAME` with `installed().native_hook`, and `tcl_spectcl::shipped_definition_bodies()` replaces the `SHIPPED_DEFINITION_BODIES` const. Second, `tcl-lib-itcl`, `tcl-lib-spectcl`, `tcl-lib-sslictcl`, each with its command module and its `definer/` grammar as `grammar.rs`. Widened for production code (the grammars are built from them): `definer`'s `METHOD_ROLES`, `CTOR_ROLES`, `BODY0_ROLES`, `INSTANCE_METHOD`, `TYPE_METHOD`, `CONSTRUCTOR`, `DESTRUCTOR`, `state`, `relation`, `declaring`, `setting`, `setting_word`, and `MemberSpec::{flat, all_refs, wrapper, optional_argument}`; P9 and P12's grammars use the same set. Tests: see plan item 499's P4 bullet; the six core tests of the earlier attempt that read `expect`'s rows go with P5. Failure sets of `tcl-registry --lib`, `tcl-registry-it`, `tcl-catalogue` and `tcl-spectcl --lib` equal the new base's. |
| P5 | done, 2 December 2026: `tcl-lib-expect` (command module only; `CaseListSpec::EXPECT` is a constant on a core type and stays). Its six core tests are in `tcl-registry-it` `it_2::expect_surface` and `tcl-catalogue/tests/shipped_set.rs` (the C7 sweep, which also gets a `catalogue-callers` allow row). Failure sets equal the base's; gates 49 of 50 (`registry-axes` as at the base). |
| P6 | in progress, not on `work`: the work so far is [`patches/handover-264-p6-tk-extraction.patch`](../../patches/handover-264-p6-tk-extraction.patch) (`git apply -3` on `8a01b388ba` or later). It extracts `tcl-lib-tk` (the command module, plus `pack`/`grid`/`place`'s `TkGeometryManagerSpec` rows as `geometry.rs`; the types and path helpers stay in the core's `tk_geometry`), moves the crate's own 31 tests (six `cfg(test)` modules, which a `test = false` crate never runs) to `tcl-registry-it` `it_2::tk_surface` against public API, and builds. Left: 26 core unit tests read Tk's rows and fail once it leaves: `model::semantic::tests::a_head_the_environment_does_not_provide_is_an_unknown_literal_head`, `registry::original_instance_descriptor_tests::original_instance_descriptor_keeps_registry_identity_prefixes_and_lifecycle`, `registry::tests::argument_roles::command_prefixes::{bind_script_form_recurses_only_the_trailing_script, canvas_bind_subcommand_script_is_a_body, command_prefixes_carry_verified_arities, selection_handle_command_is_a_command_prefix, text_tag_bind_script_is_a_body, tk_command_options_classified_prefix_vs_script, wm_protocol_handler_is_a_body}`, `registry::tests::argument_roles::role_capabilities::{dynamic_role_capabilities_cover_every_resolver_and_representative_output, dynamic_role_capabilities_cover_every_resolver_argument_shape}`, `registry::tests::construction::load_tk_dialect`, `registry::tests::lookup::ttk_widgets_require_tk_8_5`, nine in `registry::tests::script_timing` (`argument_sensitive_timing_distinguishes_registration_and_send_forms`, `callback_scripts_are_the_deferred_words_of_a_command_that_stores_no_definition`, `callback_taint_inputs_are_exact_and_exclude_tk_bookkeeping`, `classic_entry_callback_synonyms_and_spinbox_command_carry_user_text`, `constructor_option_callbacks_keep_their_original_argument_positions`, `instance_timing_requires_the_selected_provider_and_method`, `known_stored_tk_command_prefixes_are_deferred`, `shipped_script_options_distinguish_tk_callbacks_from_tcltest_bodies`, `typed_callback_inputs_preserve_unknown_prefix_slots_and_decline_expansion`), `registry::tests::variable_projection::variable_write_projection_roots_registry_global_option_targets`, and `resolved_invocation::tests::{source_options::original_teardown_source_layout_uses_selected_effective_argv, source_scripts::frozen_source_retention_does_not_drop_body_valued_callback_options, source_scripts::source_executable_value_absence_keeps_data_role_ambiguity_separate}`. They test the core's resolver over Tk's shipped rows, so they go to `tcl-registry-it` (the two `role_capabilities` sweeps over every resolver to `tcl-catalogue/tests`); several use `pub(crate)` helpers (`registry/tests.rs` imports `MethodDispatchKind`, `LiteralArgumentPrefix`), which need a public route, not a widening. |
| P7 | not started. Proposed shape, for the owner: `tcl-lib-tmsh` takes the `tmsh::` rows and `f5/tmsh_syntax.rs`; `tcl-lib-iapps` takes `commands/iapps`' own rows and `f5/iapp_metadata.rs`, depends on `tcl-lib-tmsh`, and keeps serving the `tmsh::` rows in its surface with today's `tmsh` view. The design's "the `tmsh` view as its own surface" is not taken yet: a layer is answered by one surface (`SurfaceSet::layer` takes the first that claims it), and the `iapps` layer must keep the `tmsh::` commands; a second surface over the same rows either leaks a second copy (the copy 01-surface-input decision 4 removed, and `packs_by_name` would then name both packs) or needs layers answered by the union of their surfaces, a core change. Neither module has a consumer outside `f5/mod.rs`'s re-exports. |
| P8–P13 | not started |

## Decisions

- **Named grammars (P4).** The design says the grammar constants' readers
  "read it from `spec.definition_body` instead"; the one reader that names a
  grammar by its pack spelling (`tcl-spectcl`'s `block_descriptors.rs`) had
  no spec to read. The lookup takes the shape the design gives every other
  per-surface fact a pack names: a `HookTable` family keyed by the name the
  pack writes, resolved over the installed surfaces in install order, as
  `-native ID` is. Rejected: a name field on `DefinitionBodyGrammar` (a
  surface-data change to every grammar for one reader), and keying by
  `DefinerFamily` (`tcloo` and `tcloo-abstract` share a family). A process
  that has not installed has no names, as it has no registry; the studio's
  install-free unit tests read `catalogue_values` with an empty picker.
- **New base (P4 on).** `origin/work` moved after P3. The comparisons from P4
  on are against `f44744ef63` (`tcl-registry --lib`, `tcl-registry-it`,
  `tcl-catalogue`, `tcl-spectcl --lib`: 24 failures, list in the session's
  `base2.fails`), not `75e28a6821`.

## Findings (P4)

- Item 553: `resolve_invocation(.., None)` on the `spectcl` profile registry
  resolves none of its own package words; `own_surface_query()` does.
- The studio's Rust renderer (`tcl-spec-studio` `render_rs`) targets
  `rust/tcl-registry/src/commands/<pack>/` and names a shipped grammar as
  `crate::definer::<NAME>_GRAMMAR`. Both stop being true as packages leave;
  the design's studio row ("the installed set and `Surface::source_dir`")
  covers it, to be done when the renderer is next touched or at P13.
- Upstream, not this item: `runtime/rust` does not build without libtommath
  (`obj/scalar_types.rs:404` names `crate::expr`, which is
  `cfg(have_tommath)`; from `efec6fc5c1`), so `cargo check --workspace` stops
  at `tcl-runtime` in this container; its dependents `tcl-spec-hooks-it` and
  `xtask-backing` name nothing P4 moved. `docs/generated/value-transfers.md`
  and `semantics-coverage.md` were stale for an upstream iRules row edit and
  are regenerated with P4.

## The six harnesses not run at P3 (2 December 2026, at P5)

Run once at `8a01b388ba` (P5 pushed) and at the base `75e28a6821`, each
harness alone (`--no-fail-fast`, 4 threads, `RUST_MIN_STACK` 64 MiB,
`TCL_LIBRARY` unset), and compared by test name:

| Harness | Failing lines (head) | Only at head | Only at base |
|---|---|---|---|
| `tcl-lsp-db-it` | 56 | 1 | 0 |
| `tcl-codegen-it` | 114 | 0 | 0 |
| `tcl-vm-it` | 69 | 0 | 0 |
| `tcl-lsp-core-it` | 1,370 (`core_units` 373, as 264a recorded) | 0 | 0 |
| `tcl-compiler-it` | 1,587 | 2 | 1 |
| `tcl-lsp-server-it` | 48 | 3 | 2 |

None is 264's. `tcl-compiler-it`: `helper_returning_html_escape_suppresses_irule3001`
is the base's `..._html_encode_...` renamed by `c9ed12bcab`, and
`unit_p01::irule2002_drop_in_fix::non_mechanical_replacements_get_no_fix`
expects `ip_addr`, a row `83ef5f7079` removed (BIG-IP 21.1 does not implement
it). Rerun alone at head, `tcl-lsp-db-it`'s
`dialect_seam::the_compilation_unit_sees_the_packs_commands` and
`tcl-lsp-server-it`'s `bare_autoload_head_repeatedly_reaches_a_closed_library_definition`
and `opened_workspace_symbols_use_live_text_1854` pass (load-dependent in the
full run). `document_features::a_pack_declared_configuration_member_declares_no_method`
fails alone at head and at `f44744ef63` (before P4), and at the base, alone,
its twin `a_pack_declared_member_spelling_reaches_every_provider` fails
instead: the two load packs with the same name and command into one process,
and the second sees the first's grammar (item 556).

## Checks at the end of this session (2 December 2026, at P3)

- `cargo fmt --check`, `cargo check --workspace --all-targets`: clean.
- Workspace clippy: clean in every file this item touched; the remaining
  warnings are in files it did not touch (`tcl-compiler-it` `unit_p13/alias.rs`
  and `unit_p03/param_traits_resolved_heads.rs`; `tcl-lsp-server-it`
  `commands_public.rs`, `preview_tickets_e2e/lenses_and_lifecycle.rs`,
  `readonly_reports.rs`, `workspace_diagnostics_source_public.rs`).
- `cargo xtask batch` over the `xtask-gates` list: 49 of 50, the one failure
  `registry-axes` with the same two findings as at the base. `make
  check-rust-tests-paths`, `check-host-lockfiles`, `check-python-ci-paths`,
  `check-rust-tests-runner`, `check-xtask-gates`: pass. `check-smoke-targets`
  and `check-license-headers` fail as at the base (a missing
  `compilation_unit/smoke.rs` row; 124 files the header checker rejects, none
  created here).
- `-it` harnesses, failure sets by name against the base: `tcl-registry-it`
  (against `tcl-registry`'s old targets), `tcl-catalogue`, and
  `tcl-spectcl-it`, `tcl-bigip-it`, `tcl-bigip-query-it`, `tcl-diagram-it`,
  `tcl-explorer-it`, `tcl-irules-it`, `tcl-cli-support-it`, `tcl-cshim-it`,
  `tcl-spec-hooks-it`, `tcl-spec-studio-it`, `f5-xc-it`, `bpf-tcl-ir-it`,
  `bpf-tcl-codegen-it`, `tcl-engine-tclvm-it`, `tcl-irule-test-it` (131 at
  the base plus the 7 of `tcl-spectcl`'s old `jim` target; the same 138 at the
  head, one base failure passing). The entry points' unit and integration
  tests: equal. Not run, for disk (each needs several GB of test binaries
  and the shared target filled twice): `tcl-compiler-it`, `tcl-codegen-it`,
  `tcl-vm-it`, `tcl-lsp-core-it`, `tcl-lsp-db-it`, `tcl-lsp-server-it`. Their
  only change is the install line (`tcl_catalogue::install()` for
  `tcl_registry::install_shipped()`, the same list) and, for
  `tcl-compiler-it`'s `jim` target, `install_with!` for the old
  `core_surfaces::install()`, the same list; the moved examples build.
- Rebuild set, measured statically from `cargo metadata` (reverse closure
  over normal and build edges, plus the dev edges into it): an edit in
  `tcl-lib-bpf` or `tcl-lib-thread` rebuilds 14 packages' libraries and
  binaries (the crate, `tcl-catalogue`, `bigip-report-gen-rust`, `bpf-tcl`,
  `f5-cli`, `tcl-cli`, `tcl-debugger`, `tcl-fuzz`, `tcl-lsp-server`,
  `tcl-lsp-server-it`, `tcl-mcp`, `tcl-vm-cli`, `xtask`, `xtask-backing`)
  and 21 `-it` crates' test targets, and no generic crate: the shape the
  done-when asks for. The WASM hosts are separate workspaces that take the
  catalogue. Item 259's edit (`commands/irules/active_members.rs`) is still in
  `tcl-registry`, so it rebuilds 41 packages' libraries and 22 test-only
  packages until P8. No generic crate depends on `tcl-catalogue` with any
  edge kind.

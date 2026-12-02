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

Each library move used one script: `git mv` the module to `rust/<crate>/src` (its `mod.rs` becomes `lib.rs`), rewrite `crate::` to `tcl_registry::` and `$crate::commands::<m>::` to `$crate::`, point `source_dir` at the new path, write a rows-only `Cargo.toml` (`[lib] test = false`, `doctest = false`), drop the module and its `IN_TREE` row from the core, name the crate in `tcl-catalogue` (and as a `tcl-registry-it` dev-dependency), add it to the workspace, `rust-tests-package-paths.txt`, `python-engine-package-paths.txt`, `ci.yml`'s Python path filter and an `@exclude` row of `rust-test-binary-shards.tsv` (the nextest verifier needs a lib or bin harness per package), then refresh the host lockfiles (`cargo metadata --offline` in each). The module's tests go to `tcl-registry-it` (`it_2::<m>_surface`), rewritten against public API where they named a private item. Then `cargo test -p tcl-registry --lib` and `-p tcl-registry-it -p tcl-catalogue` are compared with the previous package's failure set; a new failure is a core test that read the moved rows.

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
| P4 | tried and backed out, 2 December 2026. Moving `itcl`, `spectcl`, `sslictcl` and `expect` (the command modules only) builds with no core visibility change, but ten core unit tests then fail because they read those rows through the in-tree install: `commands::tcl::oo_objdefine::source_target_role_tests::object_target_name_preserves_both_definition_body_shapes`, `model::assembly::tests::{c7_hint_walk_counterexamples, the_tk_environment_hosts_tk_without_a_vendor_bit}`, `registry::original_document_grammar_tests::original_document_member_grammar_keeps_source_vocabulary_separate_from_execution`, `registry::tests::construction::load_expect_dialect`, `registry::tests::control_arms::{case_list_invocation_layout_is_registry_owned, expect_inline_flag_table_matches_the_oracle, inline_expect_case_flags_and_actions_are_registry_owned}`, `registry::tests::lookup::providers_in_any_dialect_names_who_offers_a_command` and `source_navigation::static_display::tests::static_display_extends_real_regex_option_rows_without_reordering_existing_union`. Each needs the P2/P3 treatment (move unchanged to `tcl-registry-it` where it uses public API, or split). Also, the rewrite of spectcl's private `object_class_arg_roles` test through `static_context_for("spectcl").commands().resolve_invocation("object_class", …).arg_roles()` returned `None` for the valid cases, so the public route needs a different environment or entry; check that before deleting anything. The `definer/` grammars (`ITCL_GRAMMAR`, `SPECTCL_*`, `SSLICTCL_*`) stay in the core until `tcl-spectcl`'s `loader/block_descriptors.rs`, which maps SpecTcl's `definition-body itcl` to `ITCL_GRAMMAR` by name, reads grammars from the installed surfaces instead (design work list 1: a named-grammar lookup over `SurfaceSet`). The extraction script used for P2–P4 is described under *Method*. |
| P5–P13 | not started |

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

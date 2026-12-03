# Item 264: extract the dialect and library crates and `tcl-catalogue`

**[completed]** 3 December 2026 (see [end of stage](#end-of-stage-3-december-2026)). Work-package breakdown, 2 December 2026. Design:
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
| P6 | `tcl-lib-tk` owns the command surface and geometry manager rows. The geometry model stays in the registry core. Registry tests that read Tk rows run in `tcl-registry-it` and the dynamic resolver census runs in `tcl-catalogue`. |
| P7 | `tcl-lib-iapps` owns iApps rows and metadata. `tcl-lib-tmsh` owns the shared rows and syntax and contributes the same descriptors to both layers. Neither crate links the BIG-IP schema or the other surface crate. The combined `it_2` shard passes 111 tests. |
| P8 | `tcl-lib-irules` owns the iRules surface, event and profile rows, command-presence lists and native transfers. The registry reads typed surface hooks. Surface tests run in `tcl-registry-it` or `tcl-catalogue`. The seven remaining core failures and moved invocation-effect failure match the earlier baseline. The integration suite also reproduces the pre-extraction `ip_addr` evidence failure. |
| P9 | `tcl-dialect-tcl` owns the Tcl command rows, hooks, TclOO grammars, closed evidence and standard Tcl data. Generic compiler and runtime consumers query the installed descriptors. Public cases run through the registry integration or catalogue suites, and core-only tests use explicit synthetic descriptors where needed. |
| P10 | `tcl-dialect-jim` owns the Rust rows and the typed source-stock recipe. Two catalogue entries preserve existing same-name Tcl and Jim precedence. Jim’s SpecTcl roster stays with `tcl-spectcl`. The Jim unit suite passes all 10 tests and the integrated shard reproduces the recorded P9 failures. |
| P11 | Ten `tcl-lib-*` crates own bundled Tcl library descriptors. Core script helpers and the C test harness have their own surfaces. The catalogue installs the individual surfaces, and xtask retains the stdlib group for its reports. The registry integration shard preserves the existing baseline. |
| P12 | The catalogue installs 213 Tcllib package surfaces. Package descriptors, version trains, Snit and Clay grammars, native transfers and evidence tables follow their owners. The roster comparison preserves 1,644 Tcllib rows and six TclOO compatibility rows in `tcl-lib-oo-util`. Catalogue package tests pass 25/25. |
| P13 | Removed the in-core command directory and the remaining test-only fallback. Studio exports use installed surface authoring directories. The retired-API scanner and nextest manifest proof pass. With fallback empty, all 849 core tests, 6 core doctests and 2 installation-contract tests pass. The Tcl fold oracle and 15 integration tests reproduce recorded failures. |


At P13, the locked workspace dependency graph shows that an edit to
either `tcl-lib-tk` or `tcl-lib-irules` affects 13 packages through normal
and build dependencies, including the edited crate and the catalogue,
plus 22 through dev dependencies. The generic
compiler, code generator, VM, registry, source, SpecTcl, Studio and LSP core
have no edge to the catalogue or any extracted surface, including through
dev dependencies. The iRules, iApps and tmsh crates have no path to the
BIG-IP schema. Item 259's wall-clock and binary-size measurements remain
open.

Studio passes 183 unit tests, the 20 renderer and 17 registry integration
checks, and 127 web tests. The [registry baseline](../../ownership/split-tests/registry-current-baseline.md)
describes the failures reproduced in the P13 run.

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
  covers it. P13 changed the renderer and the web export form to use surface IDs and authoring directories.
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

## End of stage, 3 December 2026

Checked at `c12f88019e` (`work`), against the base `4e7b93b69e` (the parent
of P1, `3f105947a2`).

### Done-when

| Clause | Evidence |
|---|---|
| The dialect and library crates build | `cargo clippy --workspace --all-targets -- -D warnings` is clean; every `tcl-dialect-*` and `tcl-lib-*` crate links into the six large `-it` harnesses below. |
| `tcl-registry` has no `commands/` directory | `git ls-tree origin/work rust/tcl-registry/src/` lists none; `tcl_registry::commands` appears only as `retired_api_gate`'s needle. |
| `registry-axes` reports the same findings | Base and head report the same two unwaived sites, `interval_bounds.rs`'s boolean-word arms (lines 562–563 at the base, 563–564 now); `docs/generated/registry-axes.md` is identical. The sites predate 264a; item 558. |
| Item 259's rebuild set | After appending `const _: u32 = 259;` to `rust/tcl-lib-irules/src/active_members.rs`, a re-run of `cargo clippy --workspace --all-targets --message-format=json` recompiled 35 packages: `tcl-lib-irules`, `tcl-catalogue`, `bigip-report-gen-rust`, `bpf-tcl`, `f5-cli`, `tcl-cli`, `tcl-debugger`, `tcl-fuzz`, `tcl-lsp-server`, `tcl-mcp`, `tcl-vm-cli`, `xtask`, `xtask-backing` and 22 `-it` crates (`bpf-tcl-codegen-it`, `bpf-tcl-ir-it`, `f5-xc-it`, `tcl-bigip-it`, `tcl-bigip-query-it`, `tcl-cli-support-it`, `tcl-codegen-it`, `tcl-compiler-it`, `tcl-cshim-it`, `tcl-diagram-it`, `tcl-engine-tclvm-it`, `tcl-explorer-it`, `tcl-irule-test-it`, `tcl-irules-it`, `tcl-lsp-core-it`, `tcl-lsp-db-it`, `tcl-lsp-server-it`, `tcl-registry-it`, `tcl-spec-hooks-it`, `tcl-spec-studio-it`, `tcl-spectcl-it`, `tcl-vm-it`). No generic crate (`tcl-registry`, `tcl-compiler`, `tcl-codegen`, `tcl-vm`, `tcl-lsp-core`, `runtime/rust`) recompiled. The WASM hosts are separate workspaces that take the catalogue. Wall-clock and binary-size measurements stay with item 259. |
| R16, one crate per package | Each `tcl-lib-*` crate's surface declares at most one package; the crates that declare none (`bpf`, `expect`, `iapps`, `tmsh`, `safe`, `spectcl`, `sslictcl`, `stdlib-core`, `test-harness`) each hold one surface. |
| Hookless crates set `test = false` and `doctest = false` | All 237 `tcl-lib-*` and `tcl-dialect-*` crates do except `tcl-lib-irules`, `tcl-dialect-tcl` and `tcl-dialect-jim`, which register hooks. |

### Large `-it` harnesses

Each harness ran alone at the base and at `4cf36ac016` (`--no-fail-fast`,
4 test threads, `RUST_MIN_STACK` 64 MiB, `TCL_LIBRARY` unset,
`TCL_LSP_JIMSH` set to the Jim oracle), compared by target and test name.

| Harness | Base | Head | Only at head | Only at base |
|---|---|---|---|---|
| `tcl-compiler-it` | 1,578 | 1,577 | 1 | 2 |
| `tcl-codegen-it` | 108 | 108 | 0 | 0 |
| `tcl-vm-it` | 60 | 59 | 0 | 1 |
| `tcl-lsp-core-it` | 1,364 | 1,365 | 1 | 0 |
| `tcl-lsp-db-it` | 47 | 47 | 0 | 0 |
| `tcl-lsp-server-it` | 38 | 39 | 2 | 1 |

Only at head, and why none is a regression from 264 or 480:

- `tcl-compiler-it` `taint::propagation::interprocedural_colours::helper_returning_html_escape_suppresses_irule3001`:
  the base's `..._html_encode_...`, renamed by `c9ed12bcab`.
- `tcl-lsp-core-it` `core_units::oo_body::descriptor_indices::tcloo_member_body_indices_cover_every_shape`:
  P9 moved it from `tcl-lsp-core`'s unit tests, where it already failed
  (`property` gives `[]` without a surface query); item 557.
- `tcl-lsp-server-it` `navigation_public::opened_workspace_symbols_use_live_text_1854`:
  load-dependent; passes alone at head.
- `tcl-lsp-server-it` `preview_tickets_e2e::document_features::a_pack_declared_configuration_member_declares_no_method`:
  item 556's race; fails alone at head, as recorded there.

### Gates and lint

- Workspace clippy: clean after the seven `assert_is_empty` sites and the
  `items_after_statements` helper in `-it` tests were fixed (item 499).
- `make xtask-gates`: 48 of 50. The moves had broken `kcs-index-links`,
  `owner-resolution`, `catalogue-callers`, `memo-type`, `grammar-bypass`,
  `value-transfers`, `semantics-matrix` and `evaluation-contexts`; each now
  reads the surface crates (`memo-type` and `grammar-bypass` scan
  `rust/tcl-dialect-*`, `rust/tcl-lib-*` and `tcl-catalogue` as registry).
  Still failing: `registry-axes` (item 558) and `file-sizes`, which lists
  `rust/tcl-cmd-core/src/clock.rs` at 2,005 lines from `383c31df92` (not
  264's; it needs a split or a row in `docs/generated/rust-file-sizes.md`).
- `cargo test -p xtask --bin xtask`: the only failure is
  `registry_axes::tests::every_file_is_clean_or_at_its_pin` (item 558).
  `catalogue_callers`'s sort test and `audit_option_dialects`' Jim
  counterexample, broken by the moves, pass again.


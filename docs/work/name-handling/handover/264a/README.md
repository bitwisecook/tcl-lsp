# Item 264a: end-of-stage pass run, 2 December 2026 (paused 28 November, resumed 1 December)

The owner paused 264a on 28 November and resumed it on 1 December. The compiler side is now finished: `tcl-compiler`, `tcl-codegen` and `tcl-vm` have no registry-reading unit tests left, and the `264a-wip` patches have all landed and been deleted. What follows records how it was done, the bugs it found, and what is left: confirming the LSP side and the end-of-stage pass.

## End-of-stage pass, 2 December 2026

Run and recorded in [end-of-stage.md](end-of-stage.md). fmt, workspace clippy and doctests are clean; every `-it` harness runs with `TCL_REGISTRY_TEST_INSTALL` empty without an install panic (tcl-vm-it's older targets now install the surfaces too), and its remaining failures are pre-existing. Nine of the 13 failing xtask gates pass again. What is left for 264a:

- the 264a-caused gate failures, filed: `kcs-index-links` and `plan-rows` (item 548), `file-sizes` (item 549);
- the owner decision on the retired-api-gate owner entries below.

## Where it stands

The ledger is `ownership/registry-test-moves.tsv`, which only shrinks. The compiler packages are tracked in `ownership/registry-test-moves-compiler.tsv`, with the per-test baseline in column 5 of `registry-test-moves-compiler-tests.tsv`.

| Crate or package | Left | State | Resume from |
|---|---|---|---|
| `tcl-compiler` P01–P13 | 0 | DONE | all packages finished 1 December 2026; ledger row removed |
| `tcl-codegen` lib | 0 | DONE | finished 1 December 2026; ledger row removed |
| `tcl-vm` lib | 0 | DONE | finished 1 December 2026, then reviewed: 156 deleted tests restored as the `script_oracle` table; ledger row removed |
| LSP-side crates | see ledger | run by a separate session | its own records under 264a |

Each patch applies with `git apply` onto `work` as of 28 November 2026. The scratch harnesses they add (`tests/pNN_draft`, `tests/p07_probe`) are not meant to land. Delete them before the final commit.

## Before applying, review these

- **`tcl-vm.patch`**: reviewed and landed on 1 December 2026; each removed test was trimmed to its public statements first, and deleted only where none survived (plan item 499).
- **`p07.patch`**: its 121 trimmed tests were never reviewed or run. Check that what remains still tests what each test's name says.
- **P05** deleted 13 tests whose public rewrite *disagreed* with the private assertion: module-lattice opacity and targets, in `tests::evaluated_bodies`, `module_bindings` and `cfg_lattice`. They may be real bugs. Their plan-499 entries say so.

## Possible real bugs the rewrites surfaced (filed 1 December 2026 as plan items 500–534)

- `tcl-codegen`, 8.5 and later: a procedure whose body is `variable {*}{v 1}` or `global {*}{v w}` gets no compiled unit, but tclsh compiles both. On 8.6, a procedure returning `[lrange "A\u0000B" 0 end]` gets no compiled unit. The compiled `source_span` of `opaque "first"` ends one byte before the lexer's span.
- `tcl-compiler` `cfg_builder/execution_regions.rs`: all 12 tests fail at baseline, because `fixture_id(.., "::p")` panics with "authored fixture body \"::p\" absent".
- `tcl-compiler` `handlers::constructed_projection_tests::computed_creation_placeholder_preserves_constructed_procedure_holder` (still in `src`) gives `::a:::${ns}::C` where `::a::${ns}::C` is expected. Not yet checked against the baseline.
- `tcl-irule-test` `LiveSession::new` panics at `live.rs:345`. Its host is `tcl9.1`, but `logical_file_recipe` hard-codes `C(V9_0)`. This blocks 39 of the 40 `tcl-irule-test-it` tests.

## Open decisions for the owner

- The retired-api-gate owner entries added for moved tests: P13's `alias.rs` (`command_table_transitions`) and `declared_frame_effects.rs`, P03's `param_traits_command_traits.rs` and `param_traits_resolved_heads.rs`, and P12's `unit_scope/call_recording.rs` (`DeclaredSurface`). Confirm them, or have those tests rewritten. Recommendation: confirm. `alias.rs` is the contract test of the bridge's own public function, and the `DeclaredSurface` files hand-build a fixture surface for the module that owns the query, as their `src` originals did inside owner paths. Building the surface from `# tcl-lsp: stub` lines instead was tried for `call_recording.rs` and gave a different answer (no lifted call for `myexpr {value:expr}`), and the frame-effect edge names (`NAME:::member`, the empty name) have no stub spelling.

## How to resume

1. Read `brief-264a-unit.md` (shared rules) and `brief-264a-compiler-pkg.md` (per-package). Their scratchpad paths refer to the old session: use any private directory instead.
2. One agent per package or crate. Apply its patch, finish it, check against the baseline, cut the tests from `src`, and record what was done under plan item 499. Lower the ledger row (read origin's value first), mark the package DONE, then delete its `264a-wip` files.
3. Several agents share one tree, so commit through a temporary index or worktree. **Pin the base commit hash once**, rather than re-reading `origin/work` between `read-tree` and `commit-tree`. A moving ref once reverted another package's commit.
4. The tools in `tools/` are copies of the agents' scripts: `vm/`, `codegen/`, `p05/`, `p06/`, `p07/`. `baselines/` holds the `tcl-vm` and `tcl-codegen` fallback-off failure sets.
5. When 264a is done, run the end-of-stage pass: workspace clippy, `make xtask-gates`, doctests, and failsets against the pre-split baselines. Then continue with 264.

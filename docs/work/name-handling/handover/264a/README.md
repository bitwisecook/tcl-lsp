# Item 264a: paused, 28 November 2026

The owner paused 264a part-way. Everything finished is on `work`. Work that was still in progress is saved as patches in `docs/work/name-handling/ownership/264a-wip/`. The shared tree has no uncommitted 264a edits.

## Where it stands

The ledger is `ownership/registry-test-moves.tsv`, which only shrinks. The compiler packages are tracked in `ownership/registry-test-moves-compiler.tsv`, with the per-test baseline in column 5 of `registry-test-moves-compiler-tests.tsv`.

| Crate or package | Left | State | Resume from |
|---|---|---|---|
| `tcl-compiler` P01, P02, P03, P05, P13 | 0 | done | — |
| P04 (analyser rest, `it_5/unit_p04`) | 159 | paused | about 157 are compiled out with `#[cfg(any())] // P04-TODO` in `unit_p04`, and their `src` originals are kept. Kit: `264a-wip/p04-tools/` (README). Two rewrites (`the_step_runs_its_route`, `body_scans_are_command_structural`) were corrected but not re-run. |
| P06 (command_binding a–n, `it_3/unit_p06`) | 366 | paused | `264a-wip/p06.patch`, `p06-notes.txt` (untrimmed extraction of all 366) |
| P07 (optimiser, registry_invocation, `it_4/unit_p07`) | 251 | paused | `264a-wip/p07.patch` holds 121 auto-trimmed tests that need review, plus a probe harness; the other 130 are listed in `p07-notes.txt` |
| P08 (lowering, cfg_builder, `it_5/unit_p08`) | 571 | paused, none moved | `264a-wip/p08.patch`: the full draft tree, `p08-tools/`, `p08-decisions.tsv` (about 120 decisions) |
| P09 (taint, shimmer, irules_checks, `it_2/unit_p09`) | 525 | paused, none moved | `264a-wip/p09.patch`: generator plus draft (309 build errors, mostly import noise), `p09-tools/` |
| P10, P11, P12 | 501, 680, 649 | not started | the per-package brief here |
| `tcl-codegen` lib | 109 | paused | `264a-wip/tcl-codegen.patch` (the 32 wasm tests, not yet compiling); the other 77 not started |
| `tcl-vm` lib | 538 | paused | `264a-wip/tcl-vm.patch` (batch 5) and `tcl-vm-batch5-499.txt`. `native_numeric_ops` (91) not started |
| LSP-side crates | see ledger | run by a separate session | its own records under 264a |

Each patch applies with `git apply` onto `work` as of 28 November 2026. The scratch harnesses they add (`tests/pNN_draft`, `tests/p07_probe`) are not meant to land. Delete them before the final commit.

## Before applying, review these

- **`tcl-vm.patch`** deletes 399 tests. Their only stated reason is that they did not compile against the public API after an automated port. Check each one for a script-level observation before you accept the deletion.
- **`p07.patch`**: its 121 trimmed tests were never reviewed or run. Check that what remains still tests what each test's name says.
- **P05** deleted 13 tests whose public rewrite *disagreed* with the private assertion: module-lattice opacity and targets, in `tests::evaluated_bodies`, `module_bindings` and `cfg_lattice`. They may be real bugs. Their plan-499 entries say so.

## Possible real bugs the rewrites surfaced (filed 1 December 2026 as plan items 500–506)

- `tcl-codegen`, 8.5 and later: a procedure whose body is `variable {*}{v 1}` or `global {*}{v w}` gets no compiled unit, but tclsh compiles both. On 8.6, a procedure returning `[lrange "A\u0000B" 0 end]` gets no compiled unit. The compiled `source_span` of `opaque "first"` ends one byte before the lexer's span.
- `tcl-compiler` `cfg_builder/execution_regions.rs`: all 12 tests fail at baseline, because `fixture_id(.., "::p")` panics with "authored fixture body \"::p\" absent".
- `tcl-compiler` `handlers::constructed_projection_tests::computed_creation_placeholder_preserves_constructed_procedure_holder` (still in `src`) gives `::a:::${ns}::C` where `::a::${ns}::C` is expected. Not yet checked against the baseline.
- `tcl-irule-test` `LiveSession::new` panics at `live.rs:345`. Its host is `tcl9.1`, but `logical_file_recipe` hard-codes `C(V9_0)`. This blocks 39 of the 40 `tcl-irule-test-it` tests.

## Open decisions for the owner

- The retired-api-gate owner entries added for moved tests: P13's `alias` (`command_table_transitions`) and `declared_frame_effects`, and P03's `param_traits_command_traits.rs` and `param_traits_resolved_heads.rs` (`DeclaredSurface`). Confirm them, or have those tests rewritten.

## How to resume

1. Read `brief-264a-unit.md` (shared rules) and `brief-264a-compiler-pkg.md` (per-package). Their scratchpad paths refer to the old session: use any private directory instead.
2. One agent per package or crate. Apply its patch, finish it, check against the baseline, cut the tests from `src`, and record what was done under plan item 499. Lower the ledger row (read origin's value first), mark the package DONE, then delete its `264a-wip` files.
3. Several agents share one tree, so commit through a temporary index or worktree. **Pin the base commit hash once**, rather than re-reading `origin/work` between `read-tree` and `commit-tree`. A moving ref once reverted another package's commit.
4. The tools in `tools/` are copies of the agents' scripts: `vm/`, `codegen/`, `p05/`, `p06/`, `p07/`. `baselines/` holds the `tcl-vm` and `tcl-codegen` fallback-off failure sets.
5. When 264a is done, run the end-of-stage pass: workspace clippy, `make xtask-gates`, doctests, and failsets against the pre-split baselines. Then continue with 264.

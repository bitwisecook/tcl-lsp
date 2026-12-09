# #2522 group 8: seed only a procedure code in the program enters

PR: https://github.com/bitwisecook/tcl-lsp/pull/2894 (branch claude/adoring-planck-olsw6e-2522b, 8c18241b, stacked on #2850 f9e666da).
The older branch claude/adoring-planck-olsw6e-2522 holds only a superseded WIP backup (8cc5f0c4); no PR uses it.

## Surface

After #2884, a lone file seeds nothing, so the regression drives multi-input `tcl diag lib.tcl other.tcl`
(value_transfers_cli `diag_seeds_no_procedure_only_its_own_library_calls`).

## Red / green (scratchpad rg.sh, logs here)

- green at 51af8e44: test ok under TCL_LSP_REQUIRE_TCLSH=all.
- red with rust/tcl-compiler/src/unit_scope.rs reverted to f9e666da: all three libraries fold:
  - library-0 lib.tcl:1:17 I230 Condition '$n' is always false
  - library-1 lib.tcl:3:16 I230 Condition '$n' is always false
  - library-2 lib.tcl:1:16 I230 Condition '$x' is always false
- The first mutual case (`relay {n} {up $n}`) passed red: `up`'s parameter is never seeded there. Replaced with `relay {n} {up 0}`.

## First suite run (51af8e44): 8 failures

- iRules: `when` bodies are lowered as procedures `::when::EVENT`, so calls from them counted as calls from an uncalled
  procedure (optimiser unused_irule_procs_o124, optimiser_coverage o124_unused_irule_procs). Fixed: CallerScope::entered_through
  treats `::when::` as entry code.
- Fixtures whose only caller was an uncalled procedure (fp/obj VAR-as-cmd pair, fp_depth dict_update, two compilation_unit
  call_site_param_constants tests, two e2e I230 tests): each now calls it from the top level.
- rust-check: rustfmt on the new test. Fixed with cargo fmt.

targets-after-irules-fix.log: all eight pass at 8c18241b.

## Suites at 8c18241b

tcl-compiler 10540/0 (6 ign), tcl-cli 372/0, tcl-lsp-server 2491/0 (6 ign); make rust-check EXIT 0; make prep-pr EXIT 0.

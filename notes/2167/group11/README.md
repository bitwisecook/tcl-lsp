# #2167 / #2179 — group 11 product-surface search (2026-12-08)

Owner: group 11 agent (session_017u5g3JVd1qKpkKB6WB3owE). Question: can any shipped product show the escape
analysis' registry threading (merged in #2178 and #2180)? The test case is a frameless-trait difference,
e.g. `puts` is `FRAMELESS_RUNTIME` under `tcl8.6` but not under `f5-irules`.

## Consumers (code map, sonnet Explore agent, then checked here)

- `CommonAotProofPlan::build` (`rust/tcl-compiler/src/common_aot_plan.rs`) has one product caller,
  `native_add::select` ← `compile_wasm`. That serves `tcl compwasm`, `tcl explore --codegen-passes`, and the
  explorer wasm GUI. LSP and MCP call `compile_wasm` with no passes, so the plan is never built there.
- Every product path is `Hosted`. `for_sealed_program()` is test-only. So `sealed-program`/`closed-program`
  always decline (`hosted-environment`) and no product lowers natively.
- Escape facts reach the plan only through slot eligibility (`has_fallback`/`has_call_fallback` →
  `proc_is_slot_eligible` → `materialisable_decision` → `actuals=no-local-slot`). `pure_leaf` is false on the
  CU path.
- `pure_leaf` (`inline_procedures`, #2179) has one product consumer: `inline_reference_bodies` in the bytecode
  compile service. It inlines only pack-declared `TclBody` reference bodies and returns early for plain
  command dispatch or an empty import set. The general user-procedure inliner is unwired.

## Product probes (`tcl explore --dialect D --json --codegen-passes direct-proc,materialisable-slot,frame-elision,native-integer,semantic-operation-specialisation`)

Binary: `target/debug/tcl` at rust 79857da2 (contains #2178/#2180). Scripts `v*.tcl` and `puts-actuals.tcl`,
JSON `*.D.json` (trimmed to the `aot` section), field `aot.nativeDeclines`:

| script | tcl8.6 | f5-irules |
|---|---|---|
| `puts-actuals.tcl` (agent's candidate: `puts [add $x $y]` in a proc) | `actuals=operand-count@::top`, `direct-call=binding-not-procedure@::outer` | identical |
| `v1-top.tcl` (constants at top level) | `actuals=hosted-top-level-observable` | same, plus `boundary=no-selected-boundary` |
| `v2-outer-args.tcl` | `actuals=actual-unproven` | same, plus `boundary=no-selected-boundary` |
| `v3`–`v5` (literal call, `puts`/`lreverse` in the callee) | `actuals=actual-unproven`, … | identical |
| `v6`–`v9` (constants and a `puts`/`[puts]`/`[lreverse]` in the caller proc) | `actuals=operand-count@::top` | identical |

- The plan's direct-call sites come from `::top` only, and top-level actuals decline as
  `hosted-top-level-observable` before any slot decision. So the escape-gated `no-local-slot` decline is
  unreachable from a product.
- The one dialect difference (`boundary=no-selected-boundary`) is the semantic-operation boundary selection
  (`native_add.rs` `selected_boundary`, iRules `puts`), not escape analysis.

Conclusion: no shipped product surface discriminates. The evidence is the merged compiler tests:
- #2178: CU path, the direct and substituted `puts` rows under `tcl8.6` and `f5-irules`;
- #2180: IR walk and interprocedural `pure_leaf`.

## Lead, not yet a finding

`var_escape/slot_resolution.rs` `call_disables_slots` still builds `frame_hash_builtins()`/`dynamic_eval_set()`
from `CommandRegistry::build_default()` and resolves through `tcl_registry::default_registry()`, whatever the
caller's registry. `tcl registry-dump` does not serialise those traits under those names, so whether any
shipped profile's sets differ is not yet measured.

## Slot-resolution lead measured (2026-12-09)

Worktree `claude/group11-2167-slots` off rust `19214ec986`. `slot-sweep/zz_slot_sweep.rs` (temporary
integration test, not committed to the product) compares slot resolution under `build_default()` (the old
answer) with each shipped profile's own registry (`static_context_for(D).commands()`), for every command in
21 profiles: bare, each first-level subcommand, then 0 to 3 literal `x` words (303,316 call shapes).

- Direct verdict (`assign_local_slots` with an eligible summary): 8 differences, all `send` under `expect`
  and `f5-irules` (`slot-sweep/sweep-rows.tsv`). `build_default()` carries Tk's `send`
  (`DYNAMIC_EVAL_BODY`), so the old answer took the proc out of slots; the profile's `send` names no local.
  The old answer was the conservative one in every case.
- Through the pipeline (`analyse_var_escape_cu_with_registry` under the profile): 0 differences. Each of
  those procs already has `has_call_fallback`, so neither answer gives `x` a slot (`sweep.log`).

So the default-registry read changes no product output. It is still the same defect class as #2167/#2179
(a registry-aware entry point answering one step from the plain default), so the registry is now threaded
through `populate_local_slots` → `assign_local_slots` → `call_disables_slots`. Test-first:
`slot_resolution_answers_from_the_registry_it_is_given` fails on base (`slot-sweep/red.log`: Expect gives
`None` for `x`, expected `Some(0)`) and passes with the change.

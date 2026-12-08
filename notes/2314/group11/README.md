# #2314 — group 11 receipts

Owner: group 11 agent (session_017u5g3JVd1qKpkKB6WB3owE).

## Status on `rust`

GitHub closed #2314 on 2026-11-12 with commit 7b1bbb01a1 ("Make tk a runnable compile target on its 8.6
core"). That commit is **not** an ancestor of `origin/rust` (`git merge-base --is-ancestor` → no). The `rust`
history of `rust/tcl-dialect/src/profile.rs` has no equivalent.

## Product reproduction (rust 79857da2, `target/debug/tcl` sha256 in `tcl-binary.sha256`)

```
tcl compwasm --dialect D plain.tcl -o tk-D.wasm      # plain.tcl: set x 1; puts $x
python3 wasm_custom.py tk-D.wasm                     # decodes the tcl.manifest custom section
```

| D | exit | manifest environment / release | package floors |
|---|---|---|---|
| `tk` | 0 | **`tcl` / `9.0`** | none |
| `tcl8.6` | 0 | `tcl8.6` / `8.6` | Itcl 4.2, Tk 8.6, tcltest 2.5.11 |
| `tcl9.0` | 0 | `tcl9.0` / `9.0` | Itcl 4.2, Tk 9.0, tcltest 2.6.1 |

A module compiled for the tk environment states plain Tcl 9.0, as the issue says (`manifest-*.txt`,
`compwasm-*.std*`). `tcl dis --dialect tk` gives the same bytecode as 8.6 and 9.0 and prints no identity. No
shipped product runs a VM pinned to tk: `tclvm` pins only release names, and the debugger is fixed at
`tcl9.0`. So the WASM manifest is the product surface for this defect.

## Next

Review 7b1bbb01a1 (base, scope, tests) against `rust`, then reproduce it test-first through `compwasm`'s
manifest.

## Archived draft 7b1bbb01a1 (review)

- Base: `work` (2026-11-12), not an ancestor of `rust`. Scope: `TK_PROFILE` gains `runtime_base`/`expr_grammar_base`
  8.6 and the octal rule; a registry Tk-floor test; the VM test
  `a_module_compiled_for_tk_states_tk_and_runs_under_a_tk_pin`.
- Not applied. On `rust` a44291bb28 a tk compile already reads numerals and `expr` under its 8.6 core
  (`tcl_dialect::grammar_of_dialect_name`, pinned by the emitter's
  `an_uncatalogued_dialect_keeps_the_target_numeral_grammar`), and a VM pinned to `DialectProfile::tk()` runs 8.6
  semantics (`vm_runtime_version`). The remaining cause is the identity stamp: `codegen::emitter::codegen_module`
  stamps `emit_profile(dialect)` = `analyser_profile()`, which sinks `tk` to the permissive fallback by design
  (cache key, KCS help filter), and the WASM backend's `module_manifest` does the same. So the module states
  `tcl`/`9.0` and the tk-pinned VM refuses it (`validate_module_profile` compares by pointer).
- The VM test is reused (adapted to `Vm::new` + `eval_source`).

## Fix (rust a44291bb28, branch claude/group11-2314)

- `emitter::module_profile(dialect)`: the environment's `unit_profile()` (the one profile that differs from
  `analyser_profile()` is `tk`). `ModuleAsm.profile` and the WASM `module_manifest` use it. `emit_profile` keeps the
  fallback for the expression grammar, unchanged.
- Red: `red-vm-test.log` — the manifest is `("tcl", "9.0")`, expected `("tk", "8.6")`. Green: `green-vm-test.log`
  (manifest `tk`/`8.6`, tk-pinned VM runs the module, `expr {010}` = 8, `string insert` absent).
- Product (`fix/`, `tcl` sha256 in `fix/tcl-binary.sha256`): `tcl compwasm --dialect tk plain.tcl` now writes a
  manifest stating `tk` / `8.6` (`fix/manifest-tk.txt`; base: `manifest-tk.txt` above, `tcl` / `9.0`). `tcl8.6` and
  `tcl9.0` are unchanged.
- WASM runtime: `tcl_engine_set_release("tk")` is refused by design (`sandbox::release_profile`: no Tcl release
  of its own), so the harness cannot pin tk (`fix/run-tk.*`, trap at the bootstrap's pin, base and fix alike). The
  runtime leaves manifest comparison to the host (`tcl_runtime_identity`); `wasm_run_pin.py` shows a module runs
  under whatever release the host pins (`fix/pin-*`: tk module under 8.6 → `1 8 1`, under 9.0 → `1 10 0`). With
  the fix a host comparing identities sees `tk` against its pin instead of a false `tcl`/`9.0` match.

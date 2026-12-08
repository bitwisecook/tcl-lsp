## Summary

- Fixes #2342. C Tcl's `tclVar.c` picks an error code from the stage that failed:
  - A failed lookup by name sets `TCL LOOKUP VARNAME <base>`. Through a compiled local slot the code is bare `TCL LOOKUP VARNAME`.
  - An unset of an absent element sets `TCL LOOKUP ELEMENT <key>`.
  - Accessing a variable that was found sets `TCL READ|WRITE|UNSET VARNAME`.

  tclvm chose the code ad hoc at each call site, about 22 of them.
- One shared owner now builds these errors. `CmdError::variable(op, base, key, miss, lookup)` in `tcl-cmd-core` takes `VarOp`, `VarMiss` and `VarLookup`. The VM decides which kind of miss occurred (`Vm::variable_miss`, `Vm::element_found`). Release gating reuses the existing `TclVersion` error-code facts through `err_with_code` and `Vm::cmd_error`.
- Proc-local reads now give C's messages: "variable is array" and "variable isn't array". They used to say "no such variable" and "no such element in array".
- A read whose traces leave it without a value reports `TCL READ VARNAME`, worded from the variable it selected before the callbacks, as `TclPtrGetVarIdx` does. This was a review follow-up. A callback that deletes or retypes the variable no longer turns the read into a lookup failure.
- C122 (audit tracker): missing interpreter paths now carry `TCL LOOKUP INTERP <path>`, from the new `CmdError::interp_not_found`. `interp delete {}` now gives C's delete-self error.
- C125, VM side: a read-trace error that `incr` or `lappend` swallows now leaves its error code on 8.5 and later.

## Validation

Pinned C Tcl from `make ensure-tcl-deps`: 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0.

- [x] New tclsh parity vectors, run from file and stdin. Each `.expect` file is the pinned tclsh output.
  - `variable_error_codes`: read, set, unset, incr, lappend and array access through names, compiled locals, links, traces and constants.
  - `interp_lookup_error_codes`.
  - `traced_read_miss`: 13 cases in which a read trace retypes, recreates or deletes the variable.

  All three failed before the fix and pass after it. All three are listed in `runtime.skip`, because runtime/rust reports `NONE` for these codes.
- [x] Probe outputs from tclvm match the C output on all five releases.
- [x] One existing expectation changed, after checking it against C: `opcode_c_parity::array_make_over_scalar_errors`. For `ARRAY_MAKE_STK` on `arr(k)`, C 8.5–9.1 print `can't set "arr(k)": variable isn't array`, which replaces `can't array set ...`.
- [x] `LANG=C.UTF-8 cargo test -p tcl-vm --no-fail-fast`: 1751 passed. `tcl-vm-cli`: 39 passed. `tcl-cmd-core`: 203 passed, plus 1 doctest. No failures.
- [x] `make rust-check`: passes, including `cargo xtask command-backing --check`.
- [x] `make prep-pr`: passes.

Performance: these changes run on error paths only. The success paths are unchanged, apart from three `match` statements rewritten as `let ... else`.

Recorded in the audit tracker, not fixed here:
- runtime/rust: variable codes are still `NONE`, and so are the runtime sides of C124 and C125.
- Behaviour owned by others:
  - `subst {$x}` inside a proc
  - `dict update` on a missing variable
  - an `upvar` target that has no value is treated as found
  - `namespace upvar` with a missing namespace
  - interp `target`, `aliases`, `share` and `transfer`

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [x] Did this change alter a compiler fact contract? No. It changes only the runtime error layer. The shared-utility contract doc records the new `CmdError` constructor.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3MMf7MtjHZG48h93SS

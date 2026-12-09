## Summary

- Fixes #2349. When `regexp` or `regsub` cannot store into a match variable, for example because the name is an array, a scalar used as an array, or a write trace fails, C Tcl's report depends on the release:
  - **8.4 and 8.5:** `couldn't set variable "NAME"`, with no `-errorcode`. These releases store without `TCL_LEAVE_ERR_MSG`.
  - **8.6 and later:** the store's own error and code, for example `can't set "m": variable is array` with `TCL WRITE VARNAME`.

  The engines got this wrong:
  - tclvm left the store's error under 8.4 and 8.5.
  - The WASM runtime's `regexp` said `couldn't set match variable` on every release, and its `regsub` lacked the 8.4/8.5 wording.
- The release rule is a new fact, `TclVersion::regex_store_error_names_variable`. The message comes from `CmdError::regex_variable_store` in `tcl-cmd-core`, and both engines apply it at their two store sites. The runtime's `regexp` now reports through `var_error`, the same route as `regsub`. A confined store still reports its refusal.
- This branch is stacked on #2815 (#2342). From 8.6, the error codes come from that PR's shared variable-error builder. This PR's own diff is the commit after it.

## Validation

Pinned C Tcl from `make ensure-tcl-deps`: 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0.

- [x] New tclsh parity vector `regex_store_errors`, with 10 cases, run from file and from stdin. The `.expect` file is the pinned tclsh output. The vector is in `runtime.skip`, because the runtime sets no variable error codes from 8.6.
- [x] New runtime test `runtime/rust/tests/regex_store_release.rs` checks the messages on all five releases.
- [x] Both regressions fail before the fix (`regex_store_errors on V8_4 from File`, and the runtime test with `couldn't set match variable`) and pass after it.
- [x] The runtime confinement case in `engine_cases.rs` no longer special-cases `regexp`.
- [x] Crate suites, one Cargo command at a time: tcl-dialect 207 passed, tcl-cmd-core 206 passed, tcl-vm 1751 passed, runtime/rust 1030 passed. No failures.
- [x] `make rust-check`: pass, including `cargo xtask command-backing --check`.
- [x] `make prep-pr`: pass.

Performance: these changes run on the error path only.

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [x] Did this change alter a compiler fact contract? No. It adds one release fact, read only by the two runtime engines.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3MMf7MtjHZG48h93SS

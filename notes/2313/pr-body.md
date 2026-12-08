## Summary

- Fixes #2313. Tcl 8.4 raises `can't read "x": no such variable` (or `no such element in array`) for `incr` of an absent scalar or element, and creates nothing. From 8.5, `incr` creates the cell at 0 first. Both tclvm and the WASM runtime created it on every release.
- The registry already records this fact as `incr`'s `safe_on_uninit` surface, which the compiler reads through `CellUpdateSemantics::creates_absent_under`. `tcl_registry::value_transfer::creates_absent_in` exposes that per-release check so both runtimes ask the same question; no new release table.
- tclvm `Vm::read_for_incr` covers the `incr` command and every INCR opcode. runtime/rust `Interp::read_for_incr` covers `incr_cmd` and `builtins::incr`, with and without libtommath. Both consult the registry only on a miss. The runtime's now-unused `read_cell` is removed.

## Validation

Pinned C Tcl from `make ensure-tcl-deps`: 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0.

- [x] Fresh `tclvm --tcl-version X` and `run_script --tcl-version X` against each tclsh on the issue's rows: top level, with an amount, through `eval` and a dynamic command word, a proc local, a local element, a missing array, and an `upvar` link to a missing variable. Every absent-cell row now matches on stdout, stderr and exit status. Before, 8.4 created the variable in every row.
- [x] New `tcl-vm/tests/cross_version_vars_e2e.rs::incr_of_an_absent_cell_follows_the_selected_release`, which also asserts each installed pinned tclsh, and new `runtime/rust/tests/incr_absent_release.rs`. Both failed before the fix and pass after.
- [x] `LANG=C.UTF-8 cargo test -p tcl-registry --no-fail-fast`: 1469 passed, 0 failed.
- [x] `LANG=C.UTF-8 cargo test -p tcl-vm --no-fail-fast`: 1748 passed, 0 failed.
- [x] `cd runtime/rust && cargo test --locked --features engine --no-fail-fast`: 1027 passed, 0 failed.
- [x] `make rust-check`: pass, including `cargo xtask command-backing --check`.
- [x] `make prep-pr`: pass.

Left for #2342 (recorded in the audit tracker): under 8.5+, `incr` swallows an erroring read trace on an absent cell. The errorCode it then leaves is not gated by release (C124), and neither engine sets one at all after the swallowed error (C125).

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [x] Did this change alter a compiler fact contract? No. It reads the existing `safe_on_uninit` fact; the compiler's use of it is unchanged.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3MMf7MtjHZG48h93SS

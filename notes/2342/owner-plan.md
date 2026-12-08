# #2342 — owner plan (read-only investigation, rust d7c1f7b7)

Owner: group 2 agent. Produced by an opus subagent reading `rust/tcl-vm` and `rust/tcl-cmd-core`; not yet built.

- C oracle: `probe.tcl` → `c-<release>.txt` (8.6.18 = 9.0.5 = 9.1.0; 8.4 all NONE; 8.5 NONE except
  `unset a(z)` → `TCL LOOKUP ELEMENT z`). VM before: `vm-<release>.txt` (fresh tclvm, wt-2273 build; the
  interp change does not touch variables).
- The code follows the failing stage: a by-name lookup failure (`TclObjLookupVarEx`/`TclLookupArrayElement`) gives
  `TCL LOOKUP VARNAME <base>` / `TCL LOOKUP ELEMENT <key>`; an access failure (`TclPtr{Get,Set,Unset}VarIdx`) gives
  `TCL READ|WRITE|UNSET VARNAME`. A compiled local slot cannot fail lookup, so local misses are READ/UNSET;
  a local scalar used as an array is bare `TCL LOOKUP VARNAME`.
- Release gating already exists: `TclVersion::has_lookup_error_code` / `has_tcl_error_code` / `release_error_code`
  (`tcl-dialect/src/version.rs:783–972`), applied by `err_with_code` and `Vm::cmd_error` (`tcl-vm/src/command.rs:1519/1530`).
- Canonical message owner: `tcl-cmd-core/src/error.rs` `CmdError` (contract
  `docs/design/contracts/shared-utility-contracts-rust.md:56`, `:788`); `CmdError::variable_read_missing` exists.
- Plan: one constructor `CmdError::variable(op, name, miss, addr)` choosing the code by stage, built with `join_list`;
  VM classifiers (`read_miss_msg`, `array_element_unset_miss_reason`) return the miss kind; ~22 sites
  (exec.rs LOAD_*/UNSET opcodes, interp.rs set/unset/element-store paths, subst/expr/dict/string/info/oo reads,
  command.rs `lookup_var_error_code`, which uses `format!` and breaks names with spaces).
- Message bugs found on the way (all releases): proc-local `set q` on an array says `no such variable`
  (exec.rs:3630 LOAD_SCALAR1 hard-codes it); proc-local `set q(k)` on a scalar says `no such element in array`
  (exec.rs:3741 LOAD_ARRAY1). 8.4 `incr a` on an array says `can't read` (release message rule, read_for_update).
- To check against C before coding: proc `set nosuch(k)`, proc `unset q(k)` on a scalar, constants (9.x), and
  disassembly of proc-body `set nosuch` / `unset nosuch`.

Owner: group 2 agent.

## 2026-12-08 implementation (worktree /home/user/wt-2342, uncommitted)

- Fast-forwarded the branch from 8fb9a54cea to origin/rust 22e1d7071c (brings #2313 read_for_incr, #2273 interp paths).
- Shared owner: `CmdError::variable(op, base, key, miss, lookup)` + `CmdError::interp_not_found` in
  rust/tcl-cmd-core/src/error.rs (`VarOp` Read/Set/Unset/Incr, `VarMiss`, `VarLookup` Name/Slot); codes built with
  `join_list`; release gating via existing `err_with_code` / `Vm::cmd_error`. `variable_read_missing` removed.
- VM classifier `Vm::variable_miss` / `variable_error` / `read_miss[_error]` replace `read_miss_msg` and
  `array_element_unset_miss_reason`; "found" = bound cell or compiled local of the frame's proc (C's slot).
- Regression vectors: rust/tcl-vm/tests/data/tclsh_parity/variable_error_codes.{tcl,expect},
  interp_lookup_error_codes.{tcl,expect}; both added to runtime.skip (runtime differs). red.log (first vector
  version, unfixed code) / green.log (tclsh_parity_e2e 2 passed).
- Probe: vm-after-<rel>.txt identical to c-<rel>.txt on all five releases.
- C122 fixed (all named "could not find interpreter" sites; `interp delete {}` now C's DELETESELF error; bad list path
  gives the list error). C124 (VM 8.4: trace failure now NONE, callback code left in ::errorCode). C125 fixed in VM
  (publish_swallowed_trace_error publishes the code 8.5+). Runtime C124/C125 NOT fixed (runtime/rust owners).
- Full suites NOT run: disk filled (0 free) during `cargo test -p tcl-vm` (linker SIGBUS); clippy not run.
- Left (other owners): runtime/rust all variable codes NONE + unset-elem messages; proc `subst {$x}` gives LOOKUP
  (VM compiler does not intern subst locals); `dict update` on a missing var succeeds; proc `array set q {a 1}` on a
  scalar words per element (codegen); upvar-target ghost cell reads as found; `namespace upvar` LOOKUP NAMESPACE;
  `interp create {nop q}`, `interp target/aliases`, share/transfer stubs; cmd_oo property read.

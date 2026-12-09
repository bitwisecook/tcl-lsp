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
- Left (other owners): runtime/rust all variable codes NONE + unset-elem messages; proc `subst {$x}` gives LOOKUP
  (VM compiler does not intern subst locals); `dict update` on a missing var succeeds; proc `array set q {a 1}` on a
  scalar words per element (codegen); upvar-target ghost cell reads as found; `namespace upvar` LOOKUP NAMESPACE;
  `interp create {nop q}`, `interp target/aliases`, share/transfer stubs; cmd_oo property read.

## 2026-12-08 suites (after coordinator "go")

- First `cargo test -p tcl-vm --no-fail-fast`: 1747 passed, 4 failed. Checked each against pinned tclsh (suite-failures.tcl):
  - 3 failures (variable_trace_semantics_e2e `unsetting_a_trace_only_array_element_fires_then_reports_it_missing`,
    `unset_element_miss_kind_survives_parent_mutation_in_its_callback`; opcode_c_parity
    `unset_array_trace_only_miss_kind_precedes_callback_mutation`) showed the NEW CODE WRONG: C 8.6–9.1 give
    `TCL UNSET VARNAME` (8.5 NONE) for an unset of a traced, undefined element; my code gave `TCL LOOKUP ELEMENT`.
    Fixed the code (new `VarMiss::UndefinedElement`, `Vm::element_found`); expectations unchanged.
  - 1 expectation changed: opcode_c_parity `array_make_over_scalar_errors`, ARRAY_MAKE_STK on `arr(k)`:
    old `can't array set "arr(k)": variable isn't array`, new `can't set "arr(k)": variable isn't array`.
    C (8.5–9.1, `set n arr(k); array set $n {}` global and in a proc): `can't set "arr(k)": variable isn't array`,
    errorCode `TCL LOOKUP VARNAME arr(k)` (8.5 NONE).
- Final: tcl-vm 1751 passed / 0 failed; tcl-vm-cli 39 / 0; tcl-cmd-core 203 + 1 doctest / 0.
  `cargo clippy -p tcl-cmd-core -p tcl-vm --lib -- -D warnings` clean (fixed 3 single_match_else into let-else);
  `cargo fmt` applied.

## 2026-12-08 Codex P2 on PR #2815 (traced read miss)

- codex-p2.tcl (13 cases); codex-p2-c-<rel>.txt pinned tclsh; codex-p2-vm-before.txt (27 diff lines),
  codex-p2-vm-after.txt (all five releases match). Rule (C TclPtrGetVarIdx, 8.6+ TCL READ VARNAME):
  element read -> "no such element in array" while a variable of the name is defined (array or scalar),
  "no such variable" once deleted; scalar read -> "variable is array" once retyped, else "no such variable".
  VM: read_var_traced_or_miss / read_elem_traced_or_miss classify after the traces by name (the VM frees
  an unset cell where C keeps it alive), used by LOAD_STK, LOAD_SCALAR1/4, LOAD_ARRAY_STK, LOAD_ARRAY1/4
  and `set`. Vector traced_read_miss (runtime.skip). tcl-vm + tcl-vm-cli 1790 passed, clippy clean.
  Commit df2da91082; replied and resolved thread 4848929646.
- Side finding while probing: `puts [list ${n}(z)]` misreads in tclvm (new tracker finding, bisected to #888):
  repro `set n a; puts [list ${n}(z)]` and `set n a; puts [list $n\(z)]`.

## CI follow-up (head 10d0b7dfbe)

- rust-tests-shard 2/5: `tcl-engine-tclvm/tests/doors.rs` expected no error code; now C Tcl's codes (checked against 8.6, 9.0, 9.1).
- rust-tests-shard 5/5: `tcl-cshim/tests/doors_e2e.rs` DIVERGENCES. Eight now match C exactly and move to CASES. `doors_global_set nsnone::q 1` gave `TCL LOOKUP VARNAME ::nsnone::q`; C gives `nsnone::q`. Fixed in `tcl-cshim/src/doors.rs` `unrooted`, which now unroots the code as well as the message.
- `make rust-check` on 10d0b7dfbe: exit 0 (`rust-check-3.log`).
- The dependent crates (`dependents-tests.log`): 1122 passed, 1 failed. The failure is `tcl-spectcl cache::tests::evaluated_rows_replay_templated_packs_and_respect_trust`. It fails only under a whole-lib `cargo test` run, also with this branch's uncommitted changes stashed, and passes when filtered to `cache::` (3/3 runs). It passes in CI under nextest (job 147913985760). This branch doesn't touch tcl-spectcl. See finding below.

## Separate finding: tcl-spectcl cache test interaction (not this issue)

Under plain `cargo test -p tcl-spectcl --lib`, `evaluated_rows_replay_templated_packs_and_respect_trust` sees unexpected entries in its redirected cache dir (`cache.rs:1200`, `assert!(cache_dir.entries().is_empty())`). The likely cause is a test elsewhere in the crate that loads a pack through the process-global cache without holding `REDIRECT_LOCK`. nextest isolates each test, so CI doesn't see it.

## Merged rust after #2821 (39ff6a4248)

- 2342 tcl-cmd-core exit 0 206 passed 0 failed
- 2342 tcl-vm exit 0 1752 passed 0 failed
- 2342 tcl-cshim exit 0 104 passed 0 failed
- 2342 tcl-engine-tclvm exit 0 38 passed 0 failed

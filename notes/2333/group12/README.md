# #2333 — group 12

Base: rust ad097fb368 plus the #2127 commit 7e6d4e5a1d (tclvm built from it,
sha256 b33b97d6eabf26bd…, `/home/user/tools/diffrel.sh`, `LIMIT_KB=2097152`).
Oracles: pinned tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0. `base/` holds
`<script>-<release>.{ref,vm}.{out,err}` and `status.tsv`.

## The issue's rows (`rows.tcl`, top level and in a procedure)

All rows match except three:

| row | releases | C | VM |
|---|---|---|---|
| `string is integer 4294967296` | 8.4, 8.5, 8.6 | 0 | 1 |
| `incr n abc`, `n` unset, top level | 8.4 | `expected integer but got "abc"` | `can't read "n"` |
| `lreplace {a b c} 5 6 x` (also in a proc, and with variable indices) | 8.4, 8.5 | `list doesn't contain element 5`, NONE | `a b c x` |

The issue's own `incr` row (`incr n $x`, `x` 1, `n` unset, 8.4) now matches:
both say `can't read "n": no such variable`.

## string is integer / wideinteger

- `sii2.tcl`: before 9.0 C answers exactly as `Tcl_GetIntFromObj` does, on
  both the command and, on 8.6, the compiled form (`INST_NUM_TYPE` 1 only for a
  value `TclGetIntFromObj` reads; `TclCompileStringIsCmd` emits `push 1; eq`).
  8.4/8.5 accept 18446744073709551615 and 0xffffffffffffffff (unsigned-long
  wrap), 8.6 refuses them. The VM accepts any wide on 8.4–8.6, and its 8.6
  compiled form (`NUMERIC_TYPE <= 3`) accepts 2^64-1 where its command form
  refuses it.
- `sii3.tcl` `-failindex`: 8.4 reports -1 whenever `strtol` reads a leading
  value outside C int (`4294967296x`, `2147483648x`, `0xffffffffg`,
  `4294967296.0`); 8.5+ report the stop index for a junk-suffixed numeral
  (`99999999999999999999x` → 20), where the VM reports -1 (8.5–9.1).
- `siw.tcl`, `siw85.tcl`: before 9.0 `string is wideinteger` accepts magnitudes
  up to 2^64-1 (`9223372036854775808`, `-18446744073709551615`), command and
  8.6 compiled; the VM caps at i64. Filed as C168.

## lreplace

C 8.4.20 and 8.5.19 `Tcl_LreplaceObjCmd`: list, `first`, `last` read, then
`first >= listLen && listLen > 0` refuses with the `first` word verbatim and no
error code (`lrep.tcl`). 8.6+ append. `{} 1 1 x` gives `x` everywhere.

## incr

`incrm.tcl` (variable states × increments × command / top-level / proc):
- 8.4 reads the increment first on every path (`Tcl_GetLongFromObj`,
  `INST_INCR_*`); the VM's command path reads the variable first.
- 8.5+ read the variable first (`TclPtrIncrObjVar`) and `TclIncrObj` refuses a
  non-number before a non-integer, the stored value first at each step; the
  VM's compiled `INCR_*` ops convert the increment to an i64 before reading the
  variable, so `incr v 99999999999999999999` raises `integer value too large`
  where C promotes to a bignum (8.5–9.1), and `set v x; incr v abc` refuses
  `abc` where C refuses `x`. Filed as C167.
- Every release adds `(reading increment)` to errorInfo for a refused
  increment and 8.4 `(reading value of variable to increment)` for a failed
  read; the VM adds neither.
- Error codes (8.6 `TCL VALUE INTEGER` vs the VM's `TCL VALUE NUMBER`, 9.x
  `TCL WRITE VARNAME` on `can't set`) belong to C158 / group 2, not here.

## Fix in progress (wt/2333, on top of #2127's 7e6d4e5a1d)

`vectors/` holds the e2e scripts and each release's real output
(`<script>-<release>.out`, exit status last). `dis.tcl` shows the compiled
forms: 8.6.18 emits `numericType … push1 "1"; eq` for `string is integer`
(both the plain and `-strict` arms) and 9.0.5 `push1 "3"; le`; on 8.6 the
compiled and command forms agree row for row (`4294967295` 1, `4294967296` 0,
`9223372036854775807` 0, `18446744073709551615` 0, ` 12 ` 1, `0x7fffffff` 1).

Shared owners:
- `tcl_dialect::TclVersion::{lreplace_refuses_first_past_end,
  incr_reads_increment_first, numeric_type_tells_c_int}`.
- `tcl_cmd_core::index::{reads_as_c_int, reads_as_wide}` (the
  `Tcl_GetIntFromObj` / `Tcl_GetWideIntFromObj` readers per release), used by
  `string_is::scan_integer` and by the VM's 8.6 `NUMERIC_TYPE` (1 / 2 / 3).
- `tcl_cmd_core::list::lreplace(…, release)` for both runtimes.
- `Vm::incr_by` (command and every `INCR_*` op): 8.4 reads the increment
  first; 8.5+ read the variable, then `incr_refused_operand` refuses the
  stored value before the increment; `(reading increment)` /
  `(reading value of variable to increment)` errorInfo frames.

Two compiler tests asserted 9.x's `LE` under an 8.6 registry
(`compiler_residual::string_is_integer_non_strict_lowers_to_numeric_type_chain`,
`optimiser_codegen_residual::cmd_subst_string_is_integer_strict_and_nonstrict`);
they now assert 8.6's `EQ`, per the disassembly above.

## Red / green and gates (wt/2333 on 7e6d4e5a1d, LANG=C.UTF-8, per-worktree target)

Red = source changes reverted, tests kept (`redgreen.sh`, `gates.sh`):

```
cargo test -p tcl-vm --test cross_version_integer_reads_e2e      integer_reads_follow_the_release FAILED
                                                                 (…agree_with_the_real_tclsh ok: tables are tclsh's)
cargo test -p tcl-vm --test run_script -- opcode_numeric_type    …splits_integers_by_width_on_8_6 FAILED
cargo test -p tcl-compiler --test compiler_residual --test optimiser_codegen_residual -- string_is_integer
                                                                 3 FAILED (8.6 emitted LE)
cd runtime/rust && cargo test --test integer_reads_release       4 FAILED
```

Green, then suites one at a time:

```
the same focused tests                                           all ok
cargo test -p tcl-cmd-core --no-fail-fast                        206 passed, 0 failed
cargo test -p tcl-dialect --no-fail-fast                         207 passed, 0 failed
cargo test -p tcl-vm --no-fail-fast                              1757 passed, 0 failed
cargo test -p tcl-compiler --no-fail-fast                        10522 passed, 0 failed
make runtime-rust-test                                           1033 passed, 0 failed
cargo xtask command-backing --check                              OK: all 393 core registry commands
make rust-check                                                  exit 0 (after cargo fmt and registering
                                                                 tcl-vm::cross_version_integer_reads_e2e in
                                                                 scripts/dev/rust-test-binary-shards.tsv, shard 3)
make prep-pr                                                     exit 0
```

PR waits on #2813 (#2127), whose commit this branch sits on.

## PR

PR #2861 (head ec1f004f78): d8391f9f07 on 7e6d4e5a1d (#2127), with rust
cbf5aa4a2c merged in. Merge after #2813. Post-merge gates, one Cargo command at
a time: tcl-cmd-core 206, tcl-dialect 207, tcl-vm 1758, tcl-compiler 10527,
runtime 1033, all passing; command-backing OK; rust-check and prep-pr exit 0.

### Review follow-up

Codex P1 (thread on `string_is.rs`, reply 4851284906): the 8.4 `-failindex` strtol prefix scan sat outside the number owner. ce7e5b4932 moves
it to `tcl_syntax::number::scan_c_long_prefix` (`CLongPrefix { stop, value }`),
pins it with `number::tests::c_long_prefix_stops_where_strtol_stops`, and lists
it in `shared-utility-contracts-rust.md`. Behaviour unchanged:
`cross_version_integer_reads_e2e` passes. Suites: tcl-syntax 593, tcl-cmd-core
206, tcl-vm 1758, tcl-compiler 10527, runtime 1033, all passing; rust-check
(owner-resolution, number-drift) and prep-pr exit 0. Thread resolved.

606d1018c3 merges rust c15ee09e0a (#2821 serde 1.0.230 for cargo-deny).
Codex review of 606d1018c3: no findings.

### After #2813 merged

The user merged #2813 at 11:14Z (51f75ee909, with #2810 and #2819). GitHub
then reported #2861 dirty; `git merge-tree` showed a clean merge, and
6ce4cb53ed merges rust 51f75ee909 into the branch with no conflicts. The diff
against rust is now only #2333's change. Gates on 6ce4cb53ed, one Cargo
command at a time: tcl-syntax 593, tcl-cmd-core 206, tcl-dialect 207, tcl-vm
1758, tcl-compiler 10528, all passing; `make runtime-rust-test` 1033 (plain
`cargo test` in runtime/rust gives 1010 because engine.rs needs
`--features engine`); command-backing OK; rust-check and prep-pr exit 0.
Pushed; Codex re-review requested; superseded CI run 48222589744 cancelled.

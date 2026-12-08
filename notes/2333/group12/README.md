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
  8.6 compiled; the VM caps at i64. Filed as C167.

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
  `abc` where C refuses `x`. Filed as C166.
- Every release adds `(reading increment)` to errorInfo for a refused
  increment and 8.4 `(reading value of variable to increment)` for a failed
  read; the VM adds neither.
- Error codes (8.6 `TCL VALUE INTEGER` vs the VM's `TCL VALUE NUMBER`, 9.x
  `TCL WRITE VARNAME` on `can't set`) belong to C158 / group 2, not here.

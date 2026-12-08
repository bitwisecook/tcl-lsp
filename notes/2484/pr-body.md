## Summary

- Fixes #2484. Tcl 8.4 to 8.6 free a double's internal value when a character read converts it to a string: `string length`, `index`, `range`, `first`, `last`, `replace`, `map`, `regsub`. The next numeric read then parses the digits `Tcl_PrintDouble` produced. Under 8.4, `set v [expr {1.0/3}]; string length $v; expr {$v*3 == 1}` gives 0. Under 8.5 and 8.6 the same happens once `tcl_precision` is below 17. Both tclvm and the WASM runtime kept the exact double.
- The issue's own explanation is slightly off. Just generating the string (`puts`, `"a$v"`, passing to a proc) keeps the double; only a conversion loses it. List conversions already behaved correctly in both engines.
- `tcl_syntax::number::double_read_back(f, printed)` returns the value those digits parse to. It is gated on the existing release fact (`NumberSyntax::precision_variable`: 8.4 to 8.6) and returns a value only when the bits differ. tclvm's `Value::to_char_text` applies it once per value; runtime/rust's `list::read_as_string` applies it on every character read. These are the character-read hooks #2477 added.
- tclvm's expr operand and math-function readers (`to_num`, `to_num_operand`, `classic_operand`, `cmp_num_of`, `cvt_to_numeric`, `classic_argument`, `read_number`) probed `as_int()` before a held double. That printed and cached the double's string at the precision in force, so `expr {$v*3}; set tcl_precision 17; puts $v` printed 12 digits where C prints 17. They now take the double first.

## Validation

Pinned C Tcl from `make ensure-tcl-deps`: 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0.

- [x] New tclsh parity vectors, run from file and stdin; the `.expect` files are each pinned tclsh's output:
  - `double_string_reread`, both engines: the issue script, 26 operations, and the integer-valued and `1e20/3` cases.
  - `double_string_reread_precision`, tclvm only: the `tcl_precision` 12/17 sequences and `foreach`. It is listed in `runtime.skip` with its reason.

  Both failed before the fix in each engine and pass after. tclvm's `the_expectations_match_each_tclsh` re-checks them live.
- [x] New unit test `number::dialect_tests::a_double_reads_back_from_its_printed_digits` (8.4 lossy; `2.0` and NaN kept; 8.5 lossy only at 12 digits; 9.0 never).
- [x] `cargo test -p tcl-syntax`: 592 passed. `LANG=C.UTF-8 cargo test -p tcl-vm --no-fail-fast`: 1748 passed. `cd runtime/rust && cargo test --locked --features engine --no-fail-fast`: 1027 passed. No failures.
- [x] `make rust-check`: pass, including `cargo xtask command-backing --check`.
- [x] `make prep-pr`: pass.

Performance:
- Character reads add one `Cell::replace` in tclvm. On a value's first character read, they also add one borrow and one thread-local read; runtime/rust adds one type-pointer comparison per read.
- The parse (at most about 24 bytes) runs only for a double read by character on 8.4 to 8.6; 9.x returns before parsing.
- Expr operands get cheaper: a held double no longer goes through `print_double` and an error allocation on every read.

Recorded in the audit tracker, not fixed here:
- C135: runtime/rust ignores `tcl_precision`.
- C136: runtime/rust's `foreach` reads a value's bytes without converting it to a list.
- `append v ""` on 8.4 and 8.5.
- `binary scan` converting the value to a byte array.

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [x] Did this change alter a compiler fact contract? No. Runtime value layer only.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3MMf7MtjHZG48h93SS

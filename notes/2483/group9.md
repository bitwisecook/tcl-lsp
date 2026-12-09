# #2483 — group 9

Branch `claude/group9-2483` off `origin/rust` 79857da256.

## Reproduction (fresh binaries, 2026-12-08)

Witnesses: `issue.tcl` (the issue program, extended with `lsearch -real`,
`-1e400`, `2e-310` and in-proc rows), `probe.tcl` (the test probe) and
`sweep.tcl` (58 numeric readers × 7 values, top level and in a proc).

```
for v in 8.4 8.5 8.6 9.0 9.1; do tclsh$v issue.tcl; tclvm --tcl-version $v issue.tcl; run_script --tcl-version $v issue.tcl; done
```

Before the change:

- tclvm (rust 79857da256): 8.4 differs from tclsh 8.4.20 on 28 lines.
  `format %f/%e`, `lsort -real`, `lsearch -real` and `binary format d/f`
  read 1e-320, 1e-400 and ±1e400 as numbers, and `<`/`==` compare
  numerically, where tclsh raises `floating-point value too large/too small
  to represent` (`ARITH OVERFLOW`/`ARITH UNDERFLOW`) or compares strings.
  Arithmetic and `sin` already matched. 8.5–9.1 match.
- runtime/rust `run_script`: 8.4 differs on 38 lines: the rows above plus
  `$x*1` and `sin($x)`, which still compute (C143). 8.5–9.1 match.
- `tcl opt --profile full` on `optw.tcl`: SAME on all five releases; the
  static folder already declines these.

## Fix

One shared reader, `tcl_syntax::number::refused_range_double(text, syntax)`
(numbers owner), gives the value `strtod` rounded a whole out-of-range
decimal to when the grammar's double read refuses it (`NumberSyntax::
double_read_rejects_range_error`, 8.4 only). `ValueError::FloatRange` takes
its message and code from `errors::float_range_error`, and
`OperandDesc::for_c84_range_error` names the operand as tclsh 8.4 does.
Consumers:

- tclvm `Value::as_double` / `ValueOps::as_double` (format, comparisons);
- tcl-cmd-core `sort::real_range_error` for `lsort -real` keys and
  `lsearch -real` patterns and elements, `binary format` d/f/r/R/q/Q;
- runtime/rust `ValueOps::as_double`, `bignum::parse_string_rep_with_syntax`
  (arithmetic, comparisons, math functions), the no-tommath reader, and the
  operand description. Its boolean read takes the rounded value, as 8.4's
  `!$x`, `if {$x}` and `?:` do (found by the sweep: refusing in the tower
  alone broke them).

Contract rows `numbers` and `sort numeric parsing` list the new entry points.

## After

```
issue.tcl  8.4–9.1: tclvm SAME, run_script SAME
probe.tcl  8.4–9.1: tclvm SAME, run_script SAME
lsearch rows (ls.tcl) 8.4–9.1: tclvm SAME, run_script SAME
sweep.tcl tclvm vs tclsh: 8.4 37 -> 1, 8.5/8.6/9.0/9.1 unchanged (27/28/22/22)
sweep.tcl run_script 8.4: 2 left, both in-range values the change cannot reach
```

The sweep's remaining lines are pre-existing and recorded separately
(C156–C160).

## Regression tests (watched failing first)

With the engine and command changes stashed (shared tcl-syntax pieces and
the `const_ops` match arm kept so it compiles):

```
cargo test -p tcl-vm-cli --test top_level_e2e an_out_of_range
  test an_out_of_range_double_string_reads_as_the_release_reads_it ... FAILED
cargo test --locked --features engine --test out_of_range_strings   (runtime/rust)
  test tcl_8_4_refuses_an_out_of_range_double_string ... FAILED
  test later_releases_read_an_out_of_range_double_string_as_a_number ... ok
```

With the fix: all pass; `tcl-syntax` unit tests
`only_tcl_8_4_refuses_a_range_spelling_as_a_double` and
`value_error_messages_match_tclsh` pass.

## Scope left out

C146 (lsort/lsearch -real parse keys with Rust's float grammar) is not
fixed here: routing keys through the engines' double read needs the
bignum and NaN rows of C157 first, or `lsort -real {99999999999999999999 2}`
would regress. The range rule lands in the shared reader both will use.

## Gates and PR (2026-12-08)

- First gate run failed for want of disk (linker bus error, `No space left on device`);
  space freed and both re-run with nothing else building:
  `make rust-check` exit 0 (/tmp/rust-check-claude-group9-2483.log),
  `make prep-pr` exit 0 (/tmp/prep-pr-claude-group9-2483.log).
- Fixes before the passing run: `cargo fmt` (root and runtime/rust), and clippy
  `needless_raw_string_hashes` on the 8.5–9.1 expected literal in `top_level_e2e.rs`.
- One commit 7ab7fe467f on ad097fb368; PR https://github.com/bitwisecook/tcl-lsp/pull/2818.

## Codex review follow-up (2026-12-08)

Codex (comment 4849038052) found the `-real` checks read the key's bytes, so a
held double (`[expr {1e-300 * 1e-20}]`, which tclsh 8.4.20 sorts, finds and
packs) was refused. Confirmed on tclsh 8.4.20; 8.5.19-9.1.0 accept every case.

Fix: `sort::real_range_error` asks `ValueOps::as_double` (typed reps first);
`binary::format_with` lets a float field take the held double of its argument
(uncounted) or list element (counted). `d1 $d` stays refused on 8.4: the count
makes it read a list element, which is spelled.

New tests `a_held_double_is_read_without_its_spelling` (runtime/rust
`out_of_range_strings`, tcl-vm-cli `top_level_e2e`) failed first with the
product files stashed:

```
runtime rc=101  test a_held_double_is_read_without_its_spelling ... FAILED
vmcli   rc=101  test a_held_double_is_read_without_its_spelling ... FAILED
```

The first draft's round-trip witness
`binary scan [binary format d [expr {0.1 + 0.2}]] d v; expr {$v == 0.1 + 0.2}`
still failed with the fix: packing was exact (343333333333d33f, as tclsh), but
our 8.4 `binary scan d` stores a twelve-digit spelling where tclsh holds a
double, so the value read back is 0.3. That scan-side loss is pre-existing and
separate; the witness now checks the packed bytes
(`binary scan ... H* h` -> `343333333333d33f` on all five releases).

Finding (not fixed here): tclvm and runtime/rust `binary scan` of f/d/q/r/R
fields under 8.4 yields a spelled value; tclsh 8.4 yields a held double
(`Tcl_NewDoubleObj`), so `binary scan $b d v; expr {$v == $x}` is 0 here and 1
in tclsh 8.4.20 for x = 0.1 + 0.2, and a scanned subnormal is later refused as
a spelling.

Follow-up gates (2026-12-09, after a container restart cut the first run):
`make rust-check` exit 0, `make prep-pr` exit 0 (logs as above). The first
attempt failed clippy `needless_raw_string_hashes` on the new expected
literals (no `"` left in them); fixed. Commit c170efbd5b on 7ab7fe467f, pushed;
reply https://github.com/bitwisecook/tcl-lsp/pull/2818#discussion_r4849634275,
thread resolved. Suites with the follow-up: tcl-cmd-core 203/0, tcl-vm 1751/0,
tcl-vm-cli 41/0, tcl-registry 1469/0, runtime 1032/0 (out_of_range_strings 3/0
rerun after the witness change).

## CI: no-tommath runtime build (2026-12-09)

`runtime-rust-tests` (job 148035302037 on 1eab8a5c55) runs `make runtime-rust-test-no-tommath`,
the runtime build without libtommath, which has no `expr`. `out_of_range_strings.rs` calls
`expr` outside `catch`, so all three cases returned `Code::Error`. Gated the suite on
`have_tommath` (as `tclsh_parity.rs` and `integer_argument_reads.rs` are) in 4ba00ff40c.
Verified in wt-2485 (which merges it): `make runtime-rust-test-no-tommath` 845 passed, 0 failed,
`out_of_range_strings` running 0 tests.

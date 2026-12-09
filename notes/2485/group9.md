# #2485 — group 9

Branch `claude/group9-2485` off `origin/rust` ad097fb368.

## Archived draft

8d2c32dc2a (base f7eabf7468, 236 commits behind rust) was reviewed, not
cherry-picked. Upstream (8c2138282, #2472) had since given tclvm the `-8`
spelling (`wide_string`) and the 8.4 wrapped literal read; the draft's tclvm
updater change is therefore obsolete. Kept from it: the 8.5 `format`
garble flag (`TclVersion::format_garbles_wide_min`) and the runtime's
bignum demotion of -2^63, both re-measured below.

## Reproduction (fresh binaries, 2026-12-08)

Witness `probe/g.tcl` (the issue program extended with `format` verbs, the
wrapped literals and an in-proc read); oracles `probe/tclsh<v>-g.txt`
(tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0; 9.0 = 9.1).

```
for v in 8.4 8.5 8.6 9.0 9.1; do
  LC_ALL=C.UTF-8 tclsh$v g.tcl; tclvm --tcl-version $v g.tcl; run_script --tcl-version $v g.tcl
done
```

Before (tclvm ad097fb368; run_script 79857da256, same numeric code):

- tclvm: 8.4, 8.6, 9.0, 9.1 SAME; 8.5 DIFF — `format %x/%X/%o/%u` of a
  computed `INT64_MIN` read the `-8` text (`fffffffffffffff8`,
  `18446744073709551608`; tclsh `8000000000000000`, `9223372036854775808`)
  and `%llx` printed `-8` (tclsh `-8000000000000000`).
- run_script: 8.6, 9.0, 9.1 SAME; 8.4 and 8.5 DIFF — never `-8`
  (the runtime never installed its release, so neither the shared `-8`
  rule nor the 8.4 wrapped read applied), 8.4 literal
  `-9223372036854775808` raised `ARITH IOVERFLOW`, 8.5 `format %d` printed
  the digits, and an 8.5 bignum -2^63 stayed a bignum.
- `tcl opt --dialect tcl8.5` folded `puts [format %d -9223372036854775808]`
  to `puts -9223372036854775808` and `format "%05d %x %lld"` to
  `{-9223372036854775808 8000000000000000 -9223372036854775808}`; tclsh 8.5.19
  prints `-8` and `-0008 8000000000000000 -8` (`probe/o2.tcl`).

## Change

- `tcl_syntax::number::print_wide`: the integer string rep under the runtime
  release (`garbles_wide_min`). tclvm's string updater and length measure and
  runtime/rust's `int_update_string` (its private `itoa` removed) use it.
- runtime/rust `install_ambient_release` installs the release
  (`set_runtime_release`), not only its grammar.
- `TclVersion::format_garbles_wide_min` (8.5) and
  `tcl_cmd_core::format::format_cmd_for_release`, used by tclvm, runtime/rust
  and the registry's static `format` fold: `%d`/`%i` (and the `ll` bignum
  path, which C demotes) spell `INT64_MIN` as `8` under the sign, width and
  precision.
- tclvm `integer_magnitude` reads a held integer rep before the string, as
  `TclGetLongFromObj` does (fixes 8.5 `%x`/`%o`/`%u`/`%llx`).
- runtime/rust: `bignum::store` demotes -2^63 (`Tcl_SetBignumObj`); `neg`
  wraps `INT64_MIN` under 8.4 (the issue's literal row). The rest of 8.4's
  wrapping arithmetic is C61.

## After

`g.tcl`: tclvm and run_script SAME on 8.4, 8.5, 8.6, 9.0, 9.1.

Out of scope, recorded separately:

- C61: run_script 8.4 `expr {-9223372036854775807 - 2}` still promotes
  (`-9223372036854775809`; tclsh 8.4 wraps to `9223372036854775807`).
- C165: tclvm keeps a held integer through `string length`/`string index`,
  which C converts to a string; so after those a garbled `INT64_MIN` reads
  as its value where 8.4/8.5 read `-8` (`probe/e.tcl`). 8.4 already did this
  before the change; 8.5 now does too, since `format` reads the held rep
  (rows 4 and 7 of `e.tcl`), while the `string equal` and `dict` rows now
  match (rows 6 and 12).

## Regression tests (watched failing first)

Product sources stashed (`git stash push -- runtime/rust/src rust/tcl-cmd-core/src
rust/tcl-dialect/src rust/tcl-registry/src rust/tcl-syntax/src rust/tcl-vm/src docs`),
tests kept:

```
cargo test -p tcl-vm-cli --test top_level_e2e int64_min
  test int64_min_is_spelled_as_each_release_spells_it ... FAILED
cargo test -p tcl-cli --test value_transfers_cli opt_formats_int64_min
  test opt_formats_int64_min_as_the_release_formats_it ... FAILED   (8.5 fold)
cargo test --locked --features engine --test wide_min_spelling      (runtime/rust)
  test int64_min_is_spelled_as_each_release_spells_it ... FAILED
```

Stash popped: all three pass. Unit tests:
`print_wide_garbles_int64_min_only_where_the_release_does` (tcl-syntax),
`only_8_5_formats_int64_min_through_its_integer_spelling` (tcl-cmd-core).

`tcl opt --profile full` on `probe/o2.tcl`, original vs rewrite under the
same file name: 8.5 DIFF before (`puts -9223372036854775808`), SAME after
(`puts -8`, `puts {-0008 8000000000000000 -8}`); 8.4, 8.6, 9.0, 9.1 SAME both.

## Rebuilt on #2483's final head (2026-12-09)

`claude/group9-2485` merged `origin/claude/group9-2483` 1eab8a5c55 (rust c15ee09e0a) as
97807008a4; clippy follow-up 61fe98390d (`assigning_clones`, `semicolon_if_nothing_returned`
in `tcl-cmd-core/src/format.rs`).
- g.tcl: tclvm and run_script SAME on 8.4.20–9.1.0.
- c2163.tcl (#2163's 8.5 case: `%d %ld %lld %x %u` over 2^63-1, 2^63, 2^64-1, 2^64, -2^63,
  -2^63-1): tclvm and run_script SAME on all five releases; tclsh 8.5.19 prints
  `format %d 9223372036854775808` as `-8`.
- o2.tcl rewrite under the same file name: SAME on all five (with the path differing, 8.4's
  error trace shows the file name, which is the only difference).
- Suites: tcl-syntax 594, tcl-dialect 207, tcl-cmd-core 204, tcl-registry 1470, tcl-vm 1752,
  tcl-vm-cli 46, tcl-cli 354, runtime/rust (engine) 1033 passed.
- `make rust-check`, `make prep-pr`: passed.

## Codex follow-up on #2882: double reads and sort keys (2026-12-09)

Codex (61fe98390d) raised two P2s: double consumers read a held `INT64_MIN` through
its `-8` spelling, and `lsort` discarded the typed `as_int` and re-parsed key bytes.
Measured on a computed `INT64_MIN` (`set n -9223372036854775807; incr n -1`):

| row | 8.4.20 | 8.5.19 | 8.6.18+ |
|---|---|---|---|
| `format %.0f $n` | `-8` | digits | digits |
| `binary format d $n` (scanned back) | `-8` | digits | digits |
| `lsort -integer [list $n -9]` | `-8 -9` | `-8 -9` | `-9223372036854775808 -9` |
| `lsort -real [list $n -9]` | `-9 -8` | `-8 -9` | `-9223372036854775808 -9` |
| `lsearch -integer [list -9 $n] -9223372036854775808` | `-1` | `-1` | match |

8.4's `SetDoubleFromAny` parses the string rep; 8.5 widens the held integer. Integer
sorts take the held value on every release. lsearch already matched tclsh.

Fix:
- `TclVersion::double_reads_int_spelling` (8.4)
- `tcl_syntax::number::wide_for_double_read`
- tclvm `Value::as_double` and `held_number_double`
- runtime/rust `typed_value::held_number_double`, used by `as_double` and `binary format`
- `tcl-cmd-core` `lsort` keeps typed keys: the `as_int` value, and the `as_double` value for `-real`. A spelling the read refuses still falls back to the old parse.

Side effect: `lsort -real {0x10 1}`, `{0o7 1}` (8.5+) and `{1_000 2}` (9.0+) now sort as tclsh does. Before, both engines raised "expected floating-point number" because Rust's `f64` parse was used.

Witness `dr.tcl`: tclvm and run_script SAME on 8.4.20–9.1.0. On the old code, tclvm `top_level_e2e int64_min_reads_as_each_release_reads_it` and runtime `wide_min_spelling int64_min_reads_as_each_release_reads_it` FAILED.

### Pre-existing, not #2485 (recorded, not fixed)

- `lsearch -sorted -integer` reads keys as a C `int` on 8.4/8.5.
  - `{1 3000000000} 3000000000` gives `-1` there and `1` from 8.6.
  - A held `INT64_MIN` key errors `integer value too large to represent as non-long integer`.
  - Both engines give `1` everywhere.
- `lsort -integer {9223372036854775808 1}` on 8.4–8.6 reads the key as an unsigned long and wraps it, giving `9223372036854775808 1`. Both engines raise `integer value too large to represent` (8.5/8.6).
- `nan` double reads:
  - tclsh 8.4 `format %.1f nan` gives `nan`; 8.5+ errors `floating point value is Not a Number`.
  - Both engines error `expected floating-point number but got "nan"` everywhere.
  - `lsort -real {nan 1}` errors with the NaN message on 8.5+, but both engines sort it.
- `binary format d 0x10` gives 8 bytes on tclsh (and `1_000` does on 9.0+), but both engines raise "expected floating-point number". Their `float_field_value` uses its own parse.
- CI's `runtime-rust-tests` runs `make runtime-rust-test-no-tommath`, which has no `expr`.
  - #2483's `out_of_range_strings.rs` failed there, so it is now gated on `have_tommath` (4ba00ff40c on #2818).
  - The `expr` test in `wide_min_spelling.rs` is gated the same way.

## Second Codex round on #2882 (e0d32e99c6 → 2b8b80182e)

Codex raised two P2s.

**1. Binary integer fields read the `-8` spelling.** Both engines packed a held `INT64_MIN` as `-8`. tclsh 8.4.20 and 8.5.19 pack the held integer for every integer field:
- `w $n` → `0000000000000080`
- `W1 [list $n]` → `8000000000000000`
- `i $n` → `00000000`
- `c1 [list $n]` → `00`

A counted field given a held scalar reads the list element that C parses from the spelling: `binary format w1 $n` packs `f8ffffffffffffff` on 8.4/8.5 and `0000000000000080` on 8.6. The engines match.

**2. 8.4 must read the object's actual spelling.** Substituting `-8` was wrong for a literal `INT64_MIN` that an integer read had cached. Measured on 8.4.20 after `set n -9223372036854775808; lsort -integer [list $n]`:
- `format %.0f $n` → `-9223372036854775808`
- `binary format d` → `000000000000e0c3`
- `lsort -real [list $n -9]` → `-9223372036854775808 -9`

The computed value gives `-8`, `00000000000020c0` and `-9 -8`.

**Fix:**
- `number::double_read_widens_held_int` (false under 8.4) replaces `wide_for_double_read` and gates the held-integer shortcut. On 8.4 the read parses the object's string rep.
- `binary::Held { double, wide }` is the held-value callback's return. Integer fields use `wide`.

**Verification:**
- Witness `dr2.tcl` (computed and literal, all fields and sorts): tclvm and run_script SAME on 8.4.20–9.1.0.
- Both witness tests FAILED on e0d32e99c6.
- Suites:

  | suite | passed |
  |---|---|
  | tcl-syntax | 595 |
  | tcl-dialect | 207 |
  | tcl-cmd-core | 204 |
  | tcl-registry | 1470 |
  | tcl-vm | 1752 |
  | tcl-vm-cli | 47 |
  | tcl-cli | 354 |
  | runtime (engine) | 1034 |
  | runtime (no-tommath) | 845 |

- `make rust-check` and `make prep-pr` passed.
- The 8.4 `o2` opt rewrite is SAME under the same file name.

### More pre-existing (8.4, not #2485)

- `binary scan d` reads its double back through the 12-digit spelling in both engines. `binary scan [binary format d 0.12345678901234567] d b; format %.17g $b` gives `0.123456789012`; tclsh 8.4.20 gives `0.12345678901234566`. Not INT64_MIN-specific; possibly #2484's read-back applied to a scan result.
- `format %.0f 0777` gives `511` in both engines, where tclsh 8.4.20 gives `777` (its `strtod` reads decimal).
- `binary format n`/`m` are accepted on 8.4, where tclsh 8.4.20 says `bad field specifier "n"`.

## Third Codex round on #2882 (2b8b80182e → b237121c4e)

Codex P2: runtime/rust's `return -code $n` with a computed `INT64_MIN` read the `-8` bytes as a valid code, so `catch` gave `2 {}`. tclsh 8.4.20 and 8.5.19 give `1 {bad completion code "-8": ...}`; a literal value quotes the full digits. tclvm already matched.

Fix: `parse_code` takes `typed_value::held_wide`, narrowed as a C `int`, before parsing the spelling. A `-code` taken from an `-options` dict is still read from its spelling. The runtime witness failed without the fix (`wmin 2 {}`).

Sweep `rc2.tcl`: about 50 integer-argument reads of a held computed `INT64_MIN`, compared on 8.4–9.1 between tclsh, tclvm and run_script. After the fix, no row diverges in runtime/rust alone because it reads the spelling.

Remaining rows, shared by both engines or predating #2485 (recorded, not fixed):

| Area | Rows | Releases | Engines vs tclsh |
|---|---|---|---|
| Index reads as C `int` | `lindex` nested, `lrange`, `lreplace`, `string index`/`range`/`replace`/`last`/`wordstart`, `regsub -start`, `lsearch`/`lsort -index` | 8.4/8.5 | Engines accept INT64_MIN as a negative index; tclsh says `bad index "-8"` |
| Count reads | `string repeat`, `lrepeat`, `format %*d`, `format %c`, `interp recursionlimit`, `info level` | 8.4–8.6 | Engines give different errors, or accept |
| `string is integer` on INT64_MIN | — | 8.4–8.6 | Engines `1`, tclsh `0` |
| `clock format`/`add` with INT64_MIN | — | 8.4–8.6 | — |
| `binary scan w` (8.4/8.5) | — | 8.4/8.5 | Engines `-9223372036854775808`, tclsh `-8` (it spells the scanned wide) |
| `incr` of a held INT64_MIN | — | 8.4 | Engines `-9223372036854775807`, tclsh `1`: it reads `-8` and adds… ⇒ C61 |
| `return -options [list -code $n]` | — | 8.5 | tclsh `1 x` |
| `upvar` level | — | 8.6 | tclsh `bad level "1"` |
| `set ::tcl_precision $n` | — | every release | runtime/rust only; tclvm and tclsh refuse it |
| `abs($n)` | — | 8.4 | runtime/rust only, part of the C61 8.4 wrapping arithmetic |

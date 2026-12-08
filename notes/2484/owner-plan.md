# #2484 owner plan — a double a char/list read converts reads back from its printed string

Worktree /home/user/wt-2484 @ 8fb9a54cea. Read-only investigation; nothing built.

## 0. Correction to the issue's model

The trigger is **not** "string form generated". It is C *converting the double
object to another type* (shimmer): `Tcl_GetUnicodeFromObj`/`Tcl_GetCharLength`
(tclStringType) or `SetListFromAny` (list). Generating the string alone
(`puts $v`, `"a$v"`, `[list $v]` then printing the list, passing to a proc,
`string equal/compare/toupper/trim`, `format %s`, `split`) keeps the exact
double. After a shimmer the next numeric read reparses the cached string —
the one generated **first**, at the precision in force then.

Lossy only where the printed string does not read back: 8.4 (default
tcl_precision 12) and 8.5/8.6 with tcl_precision 1..16. 9.0/9.1 ignore
tcl_precision (shortest digits), so shimmering is invisible numerically there.

## 1. C oracle (tclsh 8.4.20 … 9.1.0, LANG=C.UTF-8; each case a fresh interp)

Script: `set v [expr {1.0/3}]; <op>; puts [expr {$v*3==1}]/[format %.17g $v]`

8.4 default (and 8.5/8.6 after `set tcl_precision 12`) — `0/0.33333333333300003`:
string length, index, range, first, last, replace, map {x y}, regsub,
`proc q a {string length $a}; q $v`, alias (`set y $v; string length $y`),
lindex, llength, foreach, join, `lappend v`, `append v ""` (8.4/8.5 only; 8.6
leaves it), `binary scan $v a* q`, `array set a [list k $v]; string length $a(k)`.

8.4 — `1/0.33333333333333331` (kept): none, puts, `"a$v"`, `"$v"`, `[list $v]`
(+ llength/string length of the list), `[expr {$v}]`, proc pass, string
equal/compare/toupper/tolower/trim/bytelength/wordend/is double/is alpha,
`string map {} $v`, `append v` (no value), scan, format %s, split, switch,
`incr v 0` (errors), `encoding convertto`.

8.5–9.1 at default precision: every case `1/0.33333333333333331`.

Other facts (8.4):
- issue script: `1` then `0`; `expr {$v == 1.0/3}` after strlen → 0;
  `format %.17g $v` → 0.33333333333300003 (no strlen: 0.33333333333333331).
- integral `2.0` → exact (1). `1e20/3` → 0, 3.3333333333299999e+19.
- `set tcl_precision 17` before any print → exact (1).
- print at 12 (`puts $v`), then precision 17, then strlen → 0 and `$v`
  still prints `0.333333333333` (cached string is first-generated).
- `expr {$v*3}` then precision 17 then `puts $v` → 0.33333333333333331, and
  strlen then → 1: **expr never generates the string** in C.
- `[list $v]` printed at 12, `lindex` the element, strlen it → `v` is 0
  (element is the same object).
- string match: 8.4 *direct* `Tcl_StringObjCmd` match reads both by
  GetUnicode (shimmers, 0 in a script file / eval in a proc), compiled
  INST_STR_MATCH (tclExecute.c 8.4.20:2839) only when one is already
  tclStringType (1 on stdin). regexp: 0 in 8.4/8.5 eval'd, 1 in 8.6
  (glob conversion). Both left out of the vector (compiled-vs-direct, not this issue).
- 8.6 after shimmer + failed `incr`: errorCode `TCL VALUE INTEGER`, and
  representation is `double` again with the *reparsed* bits
  (0x3fd5555555553de1): the numeric read re-caches the reparsed double.
- 8.5+: a constant `expr {1.0/3}` in a body is folded to a shared literal
  whose string was printed at compile time — vectors must compute from a variable.

## 2. Engine representation today

tcl-vm (`rust/tcl-vm/src/value.rs`):
- `Obj { string, intrep, measure, string_typed }` :69-85; `IntRep::Double(f64)` :126.
- String generated lazily, cached: `text_at_depth` :248, Double → `number::print_double` :255.
- `to_char_text` :546-550 (the #2477 char-read hook) only drops a canonical
  list and sets `string_typed`; **a Double intrep survives** → bug.
- List read `list_rep` (:470ff) replaces the intrep with `ParsedList`, so
  `as_double` (:407) reparses the string → lindex/llength/foreach/join
  should already match 8.4 (vector guards it).
- Numeric reads: `as_double` :407 returns `IntRep::Double` directly and
  never caches a parse; `as_int` :301 on a Double **calls `to_str()`** (generates
  and caches the 12-digit string) and allocates an error.
- expr operands: `to_num` expr.rs:228, `to_num_operand` :291, `classic_operand`
  :572 (8.4 path), `cmp_num_of` :758 all call `as_int()` first → every double
  operand prints and caches its string and builds an error message. Pre-existing
  divergence: `set v [expr {$one/3}]; expr {$v*3}; set tcl_precision 17; puts $v`
  prints 12 digits in the VM, 17 in C. With the fix below it would also turn
  numeric (strlen → 0 where C is 1), so fix it in the same PR (step B).

runtime/rust:
- `TclObj { ref_count, bytes, length, type_ptr, internal_rep }` obj.rs:122;
  `TCL_DOUBLE_TYPE` :92, `double_update_string` :109-116 (print_double, cached).
- Char-read owner: `list::read_as_string` list.rs:224 (called from
  value_ops.rs:139 `as_character_text`, :171 `as_chars`, cmd_string.rs:249/271-272,
  cmd_regex.rs:142/147/203-204). It only converts lists → **double survives** → bug.
  `string length` goes cmd_core → `ops.char_len` → `as_character_text`
  (also the intrinsic interp.rs:2262).
- List read `ensure_list` list.rs:141 `change_type`s the double away → reparse ✓.
- Numeric reads take `TCL_DOUBLE_TYPE` first without touching the string:
  bignum.rs:169, typed_value.rs:298, value_ops.rs:216. No step-B problem here.

Printing (#2482, 0c7cb8f64b): `tcl_syntax::number::print_double` number.rs:229
over the thread-ambient `DoubleFormat` (`ambient` mod :134-185);
`NumberSyntax::double_format`/`default_precision`/`precision_variable`
grammar.rs:762/774/733 (`precision_variable()` is `Some` for Tcl84 and Tcl85
= 8.4–8.6, `None` for Tcl90/Jim).

## 3. #2477's hooks (ca698d87c8) and release gating

- Seam: `ValueOps::as_chars` tcl-syntax/src/value.rs:326 ("C's
  Tcl_GetUnicodeFromObj, which converts the value to a string").
- VM: `Value::to_char_str`/`to_char_text` value.rs:543/546,
  `forget_canonical_list` :586; ValueOps impl value_ops.rs:129/164/173.
- Runtime: `list::read_as_string` list.rs:224, ValueOps value_ops.rs:138/171.
- Gating: the hooks themselves are ungated; release differences come from
  *which* call sites invoke them (compile hooks per release,
  `release_compiled_hook`, `compiles_literals_apart`). Release facts live on
  `TclVersion`/`NumberSyntax` in tcl-dialect.

Smallest shared owner: one predicate in `tcl_syntax::number` (next to
`print_double`, which owns the ambient print), called from the two existing
char-read hooks. Gate = `ambient::get().precision_variable().is_some()`
(8.4–8.6); 9.0/9.1 return before any parse. Replace the double with the one
its string reads back as (not a string intrep): numerically identical to C
(whose next numeric read re-caches exactly that), keeps `TCL VALUE INTEGER`
from a later `incr`, and lets numeric reads stay on the typed fast path.

Cost: VM — first char read of a value still holding a Double (guarded by
`string_typed`), one RefCell borrow + thread-local read; 8.5/8.6 add one
`parse_whole` of ≤24 ASCII bytes per such value; 9.x nothing. Runtime — one
type-pointer compare per char read; a parse only for a double-typed object on
8.4–8.6. Not on arithmetic or variable paths. Step B removes work from every
VM double operand (no print, no error allocation).

## 4. Proposed diffs (not applied)

### A1. rust/tcl-syntax/src/number.rs (after `print_double`, :233)

```rust
/// The double a value holding `f` reads as once C has converted it to a
/// string or a list, where that differs from `f`: the conversion frees the
/// double, so the next numeric read parses `printed`, the string
/// `Tcl_PrintDouble` gave it. Only a release with `tcl_precision`
/// ([`NumberSyntax::precision_variable`], 8.4 to 8.6) prints digits that may
/// not read back: 8.4 at its default 12, 8.5 and 8.6 below 17. Measured on
/// tclsh 8.4.20: after `string length $v`, `format %.17g $v` of
/// `expr {1.0/3}` is `0.33333333333300003`.
#[must_use]
pub fn double_read_back(f: f64, printed: &[u8]) -> Option<f64> {
    ambient::get().precision_variable()?;
    match parse_whole(std::str::from_utf8(printed).ok()?) {
        Some(Number::Double(read)) if read.to_bits() != f.to_bits() => Some(read),
        _ => None,
    }
}
```
(NaN prints `NaN` → `Number::Nan` → kept; `Inf`, `-0.0`, `2.0` read back
bit-identical → kept.) Unit test in the existing `mod tests` (:1180): under
`set_runtime_release(V8_4)` → `double_read_back(1.0/3.0, b"0.333333333333")
== Some(0.333333333333)`, `(2.0, b"2.0") == None`; under V9_0 → `None`.

### A2. rust/tcl-vm/src/value.rs `to_char_text` (:546)

```rust
    pub(crate) fn to_char_text(&self) -> TclText {
        self.forget_canonical_list();
        let text = self.to_text();
        if !self.0.string_typed.replace(true) {
            self.forget_double_digits(&text);
        }
        text
    }

    /// Keep the double a character read leaves a double reading as: C
    /// converts it to a string, whose digits a later numeric read parses
    /// ([`number::double_read_back`]).
    fn forget_double_digits(&self, printed: &TclText) {
        let Some(f) = self.double_rep() else { return };
        if let Some(read) = number::double_read_back(f, printed.as_bytes()) {
            *self.0.intrep.borrow_mut() = IntRep::Double(read);
        }
    }
```
(`to_char_str` :543 and `ValueOps::as_chars`/`char_len`/`as_character_text`
all route here; so does `convert_regexp_operands` cmd_regexp.rs:145-161 for
regexp/regsub — note 8.6 converts a glob-able `regexp` to string match and does
not shimmer (C gives 1 at tcl_precision 12), a corner #2477 already lists as
unmodelled; regexp is kept out of the vector.)

### A3. runtime/rust/src/list.rs `read_as_string` (:224) + obj.rs

```rust
pub(crate) fn read_as_string(obj: *mut TclObj) {
    obj::forget_double_digits(obj);
    convert_from_list(obj, true);
}
```
obj.rs (next to `cache_double_rep` :372):
```rust
/// Keep the double a character read leaves a double reading as: C converts
/// it to a string, whose digits a later numeric read parses
/// ([`tcl_syntax::number::double_read_back`]).
pub(crate) fn forget_double_digits(obj: *mut TclObj) {
    if obj_type_ptr(obj) != &TCL_DOUBLE_TYPE {
        return;
    }
    // SAFETY: `obj` is live; `get_string` generates the rep it returns.
    let printed = unsafe {
        let mut len: TclSize = 0;
        let p = get_string(obj, &mut len);
        core::slice::from_raw_parts(p as *const u8, len as usize)
    };
    if let Some(read) = tcl_syntax::number::double_read_back(double_of(obj), printed) {
        // SAFETY: the double type was just checked; its rep is the bits.
        unsafe { (*obj).internal_rep = read.to_bits() };
    }
}
```
(`get_string` can return null on OOM — guard `p.is_null()` → return.)
Rename `read_as_string`'s doc to say it covers a double too.

### B. rust/tcl-vm/src/expr.rs — read a held double before the integer probe

At the top of `to_num` (:228), `to_num_operand` (:291), `classic_operand`
(:572) and `cmp_num_of` (:758, as `CmpNum::Dbl`):
```rust
    if let Some(f) = v.double_rep() {
        return Ok(Num::Dbl(f));
    }
```
C's expr reads a double-typed operand as it is (no `Tcl_GetString`); the VM's
`as_int()`-first order prints and caches the string (and builds an error)
for every double operand. `cmd_math::classic_argument` (cmd_math.rs:247)
already does this after `as_int`; move its `double_rep` check first too.

### Not in scope (record in PR "still apart")
- `append v ""` on 8.4/8.5 shimmers to a string (C), engines leave it
  (`tcl_cmd_core::var::append_bytes` var.rs:73 returns early in every release).
- `binary scan $v …` converts to a bytearray in C (0); not modelled.
- 8.4 direct `string match` reads by character unconditionally; regexp's
  glob conversion (as #2477 already notes).
- VM `representation` says `double` after a char read where C 8.6+ says `string`.

## 5. Regression tests

One vector, both engines: add `rust/tcl-vm/tests/data/tclsh_parity/double_string_reread.tcl`
+ `.expect`. Picked up by
- `rust/tcl-vm/tests/tclsh_parity_e2e.rs` (VM vs `.expect`, and live vs
  `tcl_test_support::witness_tclsh` where installed), and
- `runtime/rust/tests/tclsh_parity.rs` (every vector not in `runtime.skip`).

Drafts at /tmp/claude-0/s/701974631678/scratchpad/vec/double_string_reread.tcl and
/tmp/claude-0/s/701974631678/scratchpad/vec/double_string_reread.expect
(680 lines, file == stdin output on every release). Regenerate the expect with:
```sh
for ver in 8.4 8.5 8.6 9.0 9.1; do for e in file stdin; do echo "==== $ver $e ===="
  if [ $e = file ]; then LANG=C.UTF-8 tclsh$ver double_string_reread.tcl 2>&1
  else LANG=C.UTF-8 tclsh$ver < double_string_reread.tcl 2>&1; fi; done; done > double_string_reread.expect
```
Script (82 lines): issue script with `$one/3`; a `report` proc running 27 ops
on a fresh double via `eval` (none, concat, list, listString, pass, measure,
alias, length, index, range, first, last, replace, map, mapEmpty, equal,
compare, toupper, trim, regsub, format, lindex, llength, foreach, join,
lappend, split), printing `$name [expr {$v*3==1}]/[format %.17g $v]`;
integral and 1e20/3 cases; the whole report again after `set tcl_precision 12`
(covers 8.5/8.6); then the three precision-ordering cases (printed at 17;
printed at 12 then 17; **read by expr at 12, printed at 17** — this row needs step B).
8.4 expected rows: 0/0.33333333333300003 for measure, alias, length, index,
range, first, last, replace, map, regsub, lindex, llength, foreach, join,
lappend; 1/0.33333333333333331 for the rest. 9.0/9.1: all 1.

Optional product-surface check (AGENTS.md): `tcl` CLI run of the issue script
under `--dialect tcl8.4` for each engine, if the CLI exposes engine choice.

Gates: `make rust-check` (clippy pedantic, no `#[allow]`), `make prep-pr`.
No new files need AGPL headers (data vectors are fixtures).

## 6. Implementation outcome (uncommitted in /home/user/wt-2484)

- A1/A2/A3/B applied as planned; B also covers `cvt_to_numeric` (expr.rs) and
  `read_number` (cmd_math.rs), whose `as_int()`-first order printed a held double too.
- Vector split: `double_string_reread` (default precision, both engines; `foreach`
  row dropped) and `double_string_reread_precision` (tcl_precision cases + foreach,
  in `runtime.skip`): the WASM runtime has no tcl_precision at all, and its
  `foreach` (cmd_control.rs:699) splits the list's bytes without converting the value.
- Logs: red.log, runtime-red.log (combined vector, before the fix), green.log,
  runtime-green.log, tcl-syntax-tests.log (592 passed), tcl-vm-tests.log
  (1748 passed), runtime-tests.log (1027 passed).

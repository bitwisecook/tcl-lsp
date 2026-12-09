# r1-numerics review

Set: 2818, 2882 (stacked on 2818), 2813, 2861 (stacked on 2813), 2842, 2876, 2829, 2843.
Base origin/rust. I checked behaviour claims against tclsh 8.4.20/8.5.19/8.6.18/9.0.4 where noted. Nothing was built.

## 2818: 8.4 refuses out-of-range double spellings (#2483). Verdict: MERGE
Adds `tcl_syntax::number::refused_range_double`, `ValueError::FloatRange`/`float_range`, `OperandDesc::for_c84_range_error` and `sort::real_range_error`. Adds `binary::format_with` with a held-value callback. Both engines use these.
- Verified on tclsh 8.4: `format`/`lsort -real`/`binary format` refuse `1e-320` ("too large", ARITH OVERFLOW) and `1e-400` ("too small", UNDERFLOW). `expr +` names a subnormal "floating-point value" and an underflow/overflow "non-numeric string". `!1e-400` gives 1 and `<` compares as strings. All of this matches the code.
- nit: `rust/tcl-cmd-core/src/binary.rs` `float_field_value` reads the ambient `runtime_syntax()`. Sibling cores now take an explicit release (`format_cmd_for_release`, `repeat_in`, `lreplace(.., release)`). This is harmless for the registry fold, which declines out-of-range floats (`builtins.rs` field_decline), but it is inconsistent.
- nit: the prose bullet for `number` in the contract doc (around line 248) does not mention `refused_range_double`. Only the table row does.
- nit (unverified): in `runtime/rust/src/cmd_binary.rs`, `interp.binary_bytes(arg)` runs before `held` reads `obj_type_ptr`. If `binary_bytes` shimmers the argument to a bytearray, the held double is lost.
- Tests: `runtime/rust/tests/out_of_range_strings.rs` and `tcl-vm-cli/tests/top_level_e2e.rs` exercise product surfaces. Good.

## 2882: INT64_MIN spelling for 8.4/8.5 (#2485). Verdict: MERGE (after 2818)
Own delta over 2818: `number::print_wide`, `number::double_read_widens_held_int`, `TclVersion::{format_garbles_wide_min, double_reads_int_spelling}`, `format::format_cmd_for_release` (which replaces `format_cmd_with_model`), `binary::Held {double, wide}`, `lsort` sorting by typed keys, runtime `install_ambient_release` now installing the release, `bignum::store` demoting -2^63, and `return -code` reading the held int.
- Verified on tclsh, isolated in a proc each time: 8.4 `binary format w $n` gives 0000000000000080; `lsort -integer` gives `-8 -9`; `lsort -real` gives `-9 -8`; `format %.0f` gives -8; `return -code $n` gives `bad completion code "-8"`. On 8.5, `format %d/%05d/%lld` give `-8/-0008/-8` and `%x` gives 8000000000000000. All match. Caution: running these reads in sequence on one `$n` in 8.4 shimmers it and gives different answers. The PR's tests use fresh values, which is correct.
- should-fix: `tcl-cmd-core/src/format.rs` still exports `format_cmd` and `format_cmd_with_syntax`, and both hard-code `garbles=false`. No engine calls them now, apart from `format.rs`'s own tests. They are a trap: a new caller silently loses the 8.5 rule. Either remove them or route them through `format_cmd_for_release`. Also, `docs/design/compiler/value-evaluation.md` still names `format::format_cmd_with_syntax` as the fold core.
- nit: `lsort::real_key` (2882) falls back to Rust `parse_real` when `as_double` errors for any reason other than FloatRange. For example, `nan` sorts where tclsh errors. This is pre-existing and documented as out of scope (C146/C157).
- Tests: `wide_min_spelling.rs`, `top_level_e2e`, and `value_transfers_cli` (opt fold). Good.

## 2813: `string repeat` count as each release's C int (#2127). Verdict: MERGE
Adds `index::read_c_int`, `string::repeat_in` and `list::quoted_head`. The VM command and the `STR_REPEAT` opcode now share one path, and the opcode no longer reads a bad count as 0.
- Verified: 8.4 gives `non-long` with no code, `08` gives the octal note, `1.5` errors. 8.5 gives `TCL VALUE NUMBER` and ARITH IOVERFLOW non-long. 8.6 gives `TCL VALUE INTEGER` and too-large. `ab 3000000000` gives empty on 8.4–8.6.
- I first suspected a bug here and verified it is not one. `repeat_in` raises `result exceeds max size` with `TCL MEMORY` for 8.5 as well as 8.6, and tclsh 8.5 gives errorCode NONE. The VM's `release_sets_error_code`/`TclVersion::sets_error_code` filters `TCL MEMORY` on 8.5, and the e2e test pins NONE.
  - Unverified: whether runtime/rust's `report_cmd_error` applies the same filter. Nothing in the runtime tests pins the 8.5 code.
- nit: `no_c_int` sets 8.4/8.5 codes by hand (`CmdError::new`, `"TCL VALUE NUMBER"`). That works alongside the central `sets_error_code` gate (see Structural commonalities).

## 2861: integer reads, lreplace and incr per release (#2333). Verdict: MERGE-AFTER-FIX (after 2813)
Adds `index::{reads_as_c_int, reads_as_wide}`, `number::scan_c_long_prefix`/`CLongPrefix`, and `TclVersion::{lreplace_refuses_first_past_end, incr_reads_increment_first, numeric_type_tells_c_int}`. `string_is::class_check` now takes `release: TclVersion`. 8.6 `NUMERIC_TYPE` returns 1/2/3, with codegen `push 1; eq`. `Vm::incr_by` is shared by the command and every INCR opcode.
- Verified on tclsh: `string is integer` for 4294967296 gives 0 on 8.4–8.6. For 18446744073709551615 it gives 1 on 8.4/8.5 and 0 on 8.6. `-failindex` for `2147483648x` gives -1 on 8.4 and 10 on 8.5/8.6. `lreplace {a b c} 3 2 x` raises on 8.4/8.5 and appends on 8.6. `end+1` raises `bad index` on 8.4 and `doesn't contain element end+1` on 8.5. All match.
- should-fix (likely; not run): the 8.4/8.5 `lreplace` refusal sits only in `list_core::lreplace`. `[lreplace ...]` in a command substitution is emitted as `LREPLACE4` (`tcl-compiler/src/codegen/cmd_subst.rs` around line 1864, `emit_inline_lreplace`). I found no release gate on that path. The `LREPLACE4` handler (`tcl-vm/src/exec.rs` around line 4188) has its own splice logic and does not refuse.
  - Scenario: under `--tcl-version 8.5`, `set y [lreplace {a b c} 5 6 x]` probably gives `a b c x`, where tclsh raises.
  - The new test only covers `catch {lreplace ...}`, a statement inside a catch body.
  - Fix: route `LREPLACE4` mode 1 through `list_core::lreplace(.., release)`, or do not inline `lreplace` before 8.6 (C 8.4/8.5 do not compile it).
- should-fix: the contract "indices" row (`docs/design/contracts/shared-utility-contracts-rust.md`) lists `read_c_int` but not the new public `reads_as_c_int`/`reads_as_wide`.
- nit: `value_ops::incr_refused_operand` uses `v.to_str().trim()`. Rust's `trim` accepts Unicode whitespace that Tcl rejects, and the same file warns against exactly this in `integer_magnitude`.
- nit: the `incr` order and errorInfo frames are tclvm-only. The description does not claim runtime/rust, but that runtime's `incr` was not checked here.
- Tests: `cross_version_integer_reads_e2e.rs`, `runtime/rust/tests/integer_reads_release.rs`, and `run_script` NUMERIC_TYPE. Good.

## 2842: release character units in word/class/glob/regsub/reverse (#2177 part). Verdict: MERGE-AFTER-FIX (signature reconcile with 2861)
Adds `glob::{string_case_match_in, utf_case_match_in}` with a generic `GlobUnit` (char/u16). `string_is::class_check(.., numbers, model)` gains a model parameter, and adds `compiled_class_member`, `string::reverse_byte_units` and `word_bound` by units. The glob filters (`lsearch`, `switch`, `dict`, `array`) and `regsub` now read units.
- The logic looks right; I did not run the tclsh rows myself, and the PR's own witness covers all five releases.
- should-fix (cohesion): it reads the model from `ops.string_character_model()` (the engine's ambient), while 2813/2861 pass an explicit `release` in the same file (`dispatch_canon_in(.., release)`).
- nit (unverified): the registry `StringMatchSemantics` fold now calls the shared `string_match`. That function reads `ConstOps::string_character_model()`, which is the trait default `UnicodeScalars`, and `NEEDS` has no CHAR_MODEL axis. This is only safe if `admissible_text`'s `source_utf8` is true only for 9.x targets. If an 8.6 target is ever `source_utf8`, `string match a??b <supplementary>` folds wrong.
- Known textual conflict with 2861: `class_check` signature, `tcl-vm/src/cmd_string_is.rs`, `exec.rs` `STR_CLASS`, `runtime/rust/src/cmd_string.rs` `str_is`, and the `string.rs` test module (2861 inserts a test after `use super::*;`, where 2842 renames `fn chars` to `fn units`).

### Recommended single `class_check` signature
```rust
pub fn class_check(class: &str, s: &str, strict: bool, release: TclVersion) -> (bool, i64)
```
Derive `release.number_syntax()` and `release.string_character_model()` inside it.
- 2861 needs release facts that go beyond the grammar: the C-int width, 8.4's strtol `-failindex`, and 8.x wide reading as unsigned. `NumberSyntax` cannot express them.
- The model is a function of the release.
- Every caller already has `runtime_version()`: vm `cmd_string_is`, runtime `str_is` (2861 already switched it off the ambient `runtime_syntax()`).
- The Jim/`NumberSyntax`-only double cases stay testable through `scan_double` directly, as 2861's test helper `double()` does.
- Make `compiled_class_member(class, s, release)` match.
- `STR_CLASS` in exec.rs takes 2842's `compiled_class_member` form, which drops 2861's `class_check` edit there.

## 2876: lsort/lsearch option tables per release (#2125). Verdict: MERGE
- Verified the `must be` lists on tclsh 8.4–9.0: lsort gets `-indices`/`-nocase` from 8.5 and `-stride` from 8.6. lsearch gets `-index`/`-nocase`/`-subindices` from 8.5, `-bisect` from 8.6 and `-stride` from 9.0. 8.4 resolves `lsearch -no` to `-not`. All match.
- should-fix (design): it hand-writes four name arrays in `tcl-cmd-core`, while the registry already declares each option's release surface (`tcl-registry/src/commands/tcl/lsearch_.rs`, e.g. `-bisect` `surface: Some(SpecSurface::TCL86_PLUS)`). This follows the switch/regsub/exec precedent, but it is a second source of truth. Add a test or gate that the cmd-core tables equal the registry `OptionSpec` surfaces per release. I did not verify whether `xtask-option-registry-drift` covers it.
- nit: `options(version)`/`options(release)` is recomputed in every loop iteration (lsearch.rs, lsort.rs). Hoist it.
- Merges textually with 2818/2882 (lsort `prepare`) and 2842 (lsearch glob); the hunks are disjoint.

## 2829: 8.4 switch scans every leading `-` word (#2310). Verdict: MERGE
- Verified: 8.4 takes the last mode (`switch -glob -exact a* ...` gives exact), while 8.5/8.6 give "option already found". 8.4/8.5 use the `?switches? string pattern body ...` usage. Code matches.
- Small, in the owner (`switch::parse_options_for_call`). The parity vector has 21 cases, run from file and stdin.
- Disjoint from 2842's switch.rs hunk.

## 2843: C Tcl single-byte encoding tables (#2330). Verdict: MERGE-AFTER-FIX
Vendors 61 `S` tables per era (8.4/8.5, 8.6, 9.0/9.1), adds `encoding::{Encoding, TableEncoding, names}`, and makes `resolve_encoding(version, name)` the one resolver for convert, source, channels and exec.
- Verified that the 8.4.20 and 8.5.19 single-byte tables are identical (only jis0208 differs), and so are 9.0.4 and 9.1.0. The era split is right.
- The `encode` inversion (last byte wins), the symbol page-0 override, the 8.x undefined byte reading as itself, and the EOF byte after decoding all match `LoadTableEncoding`/`TableToUtfProc` as I read them.
- should-fix: the contract row "`encoding convertfrom` / `convertto`" (`shared-utility-contracts-rust.md` line 58) is not updated for `Encoding`, `TableEncoding`, `names`, or `resolve_encoding`'s new signature. The channel row does not list `ChannelEncoding::Table`.
- should-fix: `scripts/codegen/vendor_tcl_encodings.py --check` is not wired into any Makefile/xtask gate, so generated `table_index.rs` drift goes unchecked.
- nit: the Python script's licence header is SPDX-only, while sibling `scripts/codegen/*` carry the full AGPL block. Whether `xtask-licence-headers` accepts it is unverified.
- nit: `encoding system cp1252` still accepts only the four built-ins (`resolve_system_encoding`).

## Cohesion
1. Conflicting `class_check` signatures (2861 vs 2842): adopt `(class, s, strict, release: TclVersion)` as above.
2. `number.rs` (2818/2882/2861): the code hunks are disjoint (`print_wide` near line 230, `refused_range_double` near 484, `scan_c_long_prefix` near 1004), and the test imports only collide inside the 2818→2882 stack. The contract "numbers" row (line 42) is edited by 2818, 2882 and 2861 and will conflict. Merged entry-point list:
   `parse; parse_whole_with; scan_c_long_prefix; is_expr_number; scan_expr_number; scan_nan_payload; NumberSyntax; format_double; format_double_as; spell_double; spell_wide; print_wide; double_read_widens_held_int; NumberSpelling; refused_range_double`
   with axis text "`NumberSyntax` and expression-word grammar per release, with 8.4's double read refusing a spelling out of the double range; `NumberSpelling` (...) per release, and the runtime release's `INT64_MIN` string rep".
   The prose bullet near line 248 is edited at its start by 2861 and at its end by 2882, in adjacent hunks. Keep both, and add `refused_range_double`.
3. `tcl-dialect/src/version.rs`: 2861 and 2882 both add `TclVersion` facts next to `garbles_wide_min`. Expect an adjacent-hunk conflict; resolve it by keeping both.
4. Explicit release versus ambient release:
   - 2813/2861/2876/2829/2843 and 2882's `format_cmd_for_release` pass `TclVersion`.
   - 2818's `binary::float_field_value`, 2842's `ops.string_character_model()`, and 2882's `print_wide`/`double_read_widens_held_int` read thread-ambient state. The 2882 ones are justified, because a string updater has no context.
   - Prefer the explicit release in tcl-cmd-core entry points.
5. 2882 makes the 2818-era lsort `range_errors` code obsolete; it is in the stack, so this is fine. `sort::real_range_error` survives only for lsearch.
6. `lsort.rs`/`lsearch.rs` are touched by 2818, 2882, 2876 and 2842 in disjoint hunks.

## Order
2818 → 2882; 2813 → 2861; 2829, 2876 and 2843 are independent.
For 2842 vs 2861: land 2861 first (it is stacked on 2813), then rebase 2842 onto the release-based `class_check`. Or land 2842 first and have 2861 adopt the single signature; either way, one of them must be changed. 2876 after 2882 is easiest, because the lsort `prepare` edits are near each other.

## Structural commonalities
1. **Per-release integer and double readers (`Tcl_GetIntFromObj`/`GetLongFromObj`/`GetWideIntFromObj`/`GetDoubleFromObj`).**
   - Where they live now:
     - 2813 `index::read_c_int` and `no_c_int`.
     - 2861 `index::reads_as_c_int`, `index::reads_as_wide` and `number::scan_c_long_prefix`.
     - 2818 `number::refused_range_double` and `sort::real_range_error`.
     - 2882 `number::double_read_widens_held_int`, `print_wide`, the VM's `Value::held_int`/`held_number_double`, and runtime `typed_value::held_wide`/`held_number_double`.
     - 2861 `value_ops::incr_refused_operand`.
     - Existing `ValueOps::as_c_int` and `narrow_to_c_int`.
   - Two PRs each decide "does release R read this text as a C int/wide" (2813 the error form, 2861 the predicate), and both sit in `index.rs`, which is about indices.
   - Proposed owner: a `tcl_syntax::number::reads` module, or `tcl-cmd-core/src/int_read.rs`, holding one `IntRead { release }` type with:
     - `c_int(text) -> Result<i32, IntRefusal>`;
     - `wide(text) -> Result<i64, IntRefusal>`, with unsigned-before-9;
     - `double(text) -> Result<f64, FloatRange|NotDouble>`;
     - `c_long_prefix(text)`;
     - `held_double(int)`.
   - Predicates and refusal wording would derive from the one reading.
   - Timing: follow-up, except one pre-merge step: list `reads_as_c_int`/`reads_as_wide` in the contract row (2861).
2. **Character-unit models.**
   - 2842 has `classified_chars`, `compiled_class_member`, `reverse_byte_units`, `GlobUnit` (u16 vs char), and `utf_case_match_in`'s 8.6-whole rule.
   - The codebase already has `TclText::index_units(model)`/`indexed_units(model)`.
   - Elsewhere in the 81 PRs, anything touching `StringCharacterModel` (string compare C58, `-start` C22/C64) will need "unit read by `TclStringMatchObj`" versus "unit read by `Tcl_UtfToUniChar`/`Tcl_StringCaseMatch`" versus "unit read by the `StringIsCmd` classifier".
   - Proposed owner: `tcl_syntax::text`, with a `UnitReader` enum `{ StringUnits(model), UtfCaseMatch(model), Classifier(model) }` that yields `Option<char>`/`u16` units. Glob, class and reverse would consume it.
   - Timing: follow-up.
3. **Release error-code gating.**
   - The central fact is `TclVersion::sets_error_code`/`release_error_code`, used by the VM's `cmd_error`.
   - 2813 still sets codes by hand per release in `index::no_c_int` and `string::repeat_in`: `CmdError::new` for 8.4, an explicit `TCL VALUE NUMBER` for 8.5, and `TCL MEMORY` for 8.5, which only the VM filter strips.
   - 2861's `lreplace` uses `CmdError::new`, so it has no code.
   - 2815 (outside this set) builds stage-based variable error codes in tcl-vm interp.rs.
   - Proposed owner: cores always attach the newest code, and `CmdError` → completion applies `release_error_code` in one place shared by both engines, e.g. a `tcl_cmd_core::error::for_release(CmdError, TclVersion)` that the VM and runtime adapters both call.
   - Timing: verify before merge that runtime/rust's `report_cmd_error` applies the same filter, otherwise 8.5 `string repeat` overflow leaks `TCL MEMORY`. Unify as a follow-up.
4. **Per-release option tables duplicated from the registry.**
   - 2876 lsort/lsearch, existing switch/regsub/exec, and 2829's usage strings each restate data that registry `OptionSpec.surface` holds.
   - Proposed owner: generate or check the cmd-core `OptionTable` per release from the registry specs (`xtask-option-registry-drift`, or a cmd-core table test against `tcl-registry`).
   - Timing: follow-up, with a drift test before or at merge of 2876.
5. **"Held number before spelling" callbacks.**
   - 2818/2882 `binary::format_with` takes a `held` closure.
   - 2882 `lsort` uses typed keys; 2882 runtime `return -code` reads `held_wide`; the VM has `held_int`.
   - Each engine adapter re-implements "read the intrep, not the string".
   - Proposed owner: a `ValueOps::held_number(&Value) -> Option<Number>` trait method, with the release's widen rule applied in the core. This would remove the `Held` closure plumbing from `binary::format_with`.
   - Timing: follow-up.

# #2177 — group 9 continuation (2026-12-09)

Branch `claude/group9-2177` off `rust` a44291bb28 (worktree /home/user/wt-2177).

## Measured (tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0; LC_ALL=C.UTF-8; stdin and file agree)

Subject `a<U+1D11E>b c` (and `a<U+1D11E>b`), U+1D11E built with
`encoding convertfrom utf-8 "\xf0\x9d\x84\x9e"`:

| | 8.4/8.5 | 8.6 | 9.x |
|---|---|---|---|
| wordstart 3, wordend 0, wordstart 1 | 3 2 0 | 3 1 1 | 3 1 1 |
| compiled `string is alnum "${g}x"` / `print $g` | 0 0 | 0 0 | 0 1 |
| command `string $is alnum "${g}x"` / `print $g` | 0 0 | 1 1 | 0 1 |
| `string is alpha -failindex f "a$g!"` | 0, 2 | 0, 2 | 0, 1 |
| `string match` a?b* / a??b* / a????b* | 0 0 1 | 0 1 0 | 1 0 0 |
| `regsub -all . a${g}b Z` | 6 Zs | 4 | 3 |
| `regsub -start 2 . a${g}b Z` (hex) | 61c3b05ac284c29e62 | 61eda0b45a62 | 61f09d849e5a |
| `string reverse a${g}b` (hex) | 8.5: 62c29ec284c29dc3b061 | 62f09d849e61 | 62f09d849e61 |
| lsearch -glob a????b / a?b | 0 -1 | -1 0 | -1 0 |
| switch -glob | 4 | 1 | 1 |
| array names a?b / a????b, array get a????b | 0 1 2 | 1 0 0 | 1 0 0 |

8.6 `string is`: `StringIsCmd` reads UCS4 and classifies `ch & 0xFFFF`
(U+1D11E as Hangul U+D11E, a letter); `INST_STR_CLASS` reads UTF-16 units
(`TclUniCharToUCS4` is one unit at TCL_UTF_MAX 3), so a half is in no class.
tclsh compiles proc/loop/eval bodies and stdin commands, not a script file's
top level.

8.6 `string match`: `TclStringMatchObj` reads UTF-16 units for a string-typed
or untyped subject, `Tcl_StringCaseMatch` (UCS4) otherwise; compiled
`INST_STR_MATCH` reads units only when an operand is string-typed. Modelled
after Codex's second P2 on #2842 (below); runtime/rust sees the string type
only for lists (residual).

## Fixed on the branch

wordstart/wordend, `string is` (command and compiled forms), `string match`,
the Tcl_StringCaseMatch glob filters (lsearch, switch, dict keys/values/filter,
array names/get/unset), regsub over release units (C63: -start, count,
captures, result rebuilt from units), 8.5 string reverse.

## Findings / residuals

- tclvm and runtime/rust have no `case` command on 8.4–8.6 (`invalid command
  name "case"`; tclsh 8.4.20–8.6.18 run it). Shared `case::select` serves only
  the folder. Not fixed here.
- runtime/rust tracks string type only for lists (`list::is_string_typed`):
  a plain string a character read made a string still reads by scalars in
  its compiled 8.6 `string match`, where tclsh reads units.
- `info`/`namespace` name patterns still glob by scalars on 8.4/8.5.
- C58, C22, C64, C66, C67 unchanged.
- tclvm does not compile `string is CLASS` nested in another command's words
  (`list [string is alpha $g]` → `invokeStk1 4`), nor `string is CLASS -strict`
  at all; tclsh 8.6.18/9.0.5 compile both to `strclass` (the strict form as
  `dup; strclass; jumpTrue1; pop; push 0; jump1; push ""; strneq`). Under 8.6
  a supplementary character then reads as the command's `ch & 0xFFFF` class
  rather than the compiled per-unit class (`list [string is alnum "${g}x"]
  [string is print $g] [string is alpha -strict $g]` in a proc: tclsh `0 0 0`,
  tclvm `1 1 1`). Codegen gap, not fixed here; the tclvm witness uses `set x
  [string is ...]`, which both compile. `tcl dis --dialect tcl8.6` vs
  `::tcl::unsupported::disassemble proc`, 2026-12-09.
- `regexp_indexed_patterns_do_not_reuse_scalar_patterns_from_the_cache` seeded
  its scalar entry from 8.4 `regsub`, which now compiles by units; it seeds
  from 9.0 `regsub` instead (same cache target).
- Codex P2 on #2842 (glob.rs): the 8.6 unit path stood surrogate halves in
  for plane-15 private-use chars, so bracket ranges lost unit order. Real:
  tclsh 8.6.18, string-typed subject `a<U+1D11E>b c`: `a\[퟿-\]*`
  and `a\[-<U+1D11E>\]*` give `1 1` (8.4.20/8.5.19 `0 1`, 9.0.5/9.1.0
  `0 1`). Fixed by a generic-unit matcher (scalar or raw u16; ranges by
  value, case folded through the BMP char). With a fresh concatenation as
  subject, stdin (compiled `INST_STR_MATCH`, pure string) reads scalars (`0`)
  where file mode (`TclStringMatchObj`, string-typed) reads units (`1`) —
  the known type-split residual; the witness uses the string-typed `$s`.
- Note for scripting probes: a heredoc through the tool turned `Ａ` into
  the raw character; 8.x then read it as three Latin-1 chars. Generate Tcl
  probes with escapes from Python (chr(92)).
- Codex P2 #2 on #2842 (exec.rs STR_MATCH): passing the unit model
  unconditionally read a pure string by units in compiled 8.6 matching
  (`proc m s {string match a?b $s}; m "a${g}b"` is 1 in tclsh 8.6.18). Real.
  Fix: `INST_STR_MATCH` reads units (`string_case_match_in`) only for a
  string-typed operand, else as `Tcl_StringCaseMatch` (`utf_case_match_in`),
  in tclvm's `STR_MATCH` and runtime/rust's compiled hook; the command form's
  shared owner `tcl_cmd_core::string::string_match` reads units for an
  untyped-or-string subject, else `utf_case_match_in` (a list subject was
  read by units). The engines' own `string match` fallbacks are unreachable
  (`dispatch_canon_in` answers `match`), left unchanged. Measured, 8.6.18
  stdin: fresh `$t`, compiled `a?b`/`a??b` `1 0`, command `0 1`; list `$l`
  command `1 0`; 9.x `1 0` throughout; 8.4/8.5 `0 0`. 8.6 file mode reads the
  compiled `$t` match `0 1` (top level uncompiled; `$t` built as a string).
- tclvm does not compile `string match` nested in another command's words
  either: `lappend out [string match a?b $t]` gave the command's `0 1` on
  8.6 with the fix; `set m [string match a?b $t]` gives `1 0`. The tclvm
  witness uses `set` words.
- Registry folding (`value_transfer` builtins call the shared owner, whose
  `ValueOps::is_untyped_or_string` defaults to false) now reads as compiled
  `INST_STR_MATCH` reads two literals: `Tcl_StringCaseMatch`. 8.6.18 reads
  `"a\U0001D11Eb"` as `a<U+FFFD>b` (length 3), so `\U` literals do not split.

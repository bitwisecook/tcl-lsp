# Validation: #3120 (#3110), merged as 45001a83, compared with base 3d01e59e

Validator: Opus. The steward hand-verified `memory`, `registry` and `re_quote` on tclsh 8.6 and 9.0, and ran `tcl diag` on both the merged and the base build.

**Verdict: PARTIAL.** Final-review findings F1, F3 and F4 hold. F2 is only partly fixed. The residue is filed as #3199 (C352), a regression from base.

- **Old repros:** all 76 cases plus the F1–F4 files were re-run. F1, F3 and F4 now match tclsh (W123), and F4 was checked over the LSP.
- **#3199 (C352):** renames onto `memory`, `registry` and `re_quote` give false E001/E002 in every dialect, where base gave nothing. A further group of names drops a correct W123:
  - `regex_quote`, `disabled_in_irules`, `filename` and `http`;
  - `unload` on 8.4 and `timerate` on 8.6, where the version gating is wrong.
  A sweep of about 370 other names matches tclsh.
- **New fixtures:** 90 new fixtures across 8.4, 8.6 and 9.0. There are no wrong "rename failed" claims beyond #3199.
- **Conservative misses:** some failed renames are missed. They are equal to base.
- **Older, equal on base, not filed:**
  - `namespace eval n {rename ::a ::n::a}; puts [a]` gives no W123;
  - a computed rename source gives no W123;
  - `rename \x62 {}` gives a spurious W123;
  - an E003 after an `eval` deletion is wrong.
- **LSP:** definition after `catch {rename a b}` is now correct.
- **Corpus:** 213 tcllib files (all 67 that use `rename`) show 0 differences.
- **Panics:** none.
- **`runtime/rust` parity:** no runtime vectors were added.

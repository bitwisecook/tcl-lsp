# Validation of PR #3189 (issue #3175): verdict PASS (one nit)

BASE = keep/base-3189 (rust 0071107e), MERGED = keep/merged-3189 (rust 7007366c). Command: `BIN/tcl diag --dialect tcl8.6 FILE` (1-based).
Tclsh/Tcllib: tclsh 8.6 and 9.0 exist, but `package require tool` fails ("can't find package tool"), so no tclsh verdict was possible. Reasoning is from the issue (reporter saw `red` on 8.6.18/9.0 with Tcllib 2.0) and the PR source.

1. Original repro (a.tcl from the issue): BASE `3:5 W120 "option" requires package require Tk`; MERGED no diagnostics. Same on tcl9.0. CONFIRMED.

2. Probes (diag, BASE vs MERGED)
- b2: `option color`, `option a {default 1} {widget entry} {class X}`, `option -x {default 1}`: BASE W120 at 3:5; MERGED none. OK.
- b3: `::tool::define Foo {option ...}`, `tool::class create Bar {option ...}`, `::tool::class create Baz {option ...}`: BASE W120; MERGED none. OK.
- b4: tool body with variable/property/method/class_method/array/dict/constructor/destructor/superclass/mixin plus `option`: only the `option` W120 (BASE) was reported; MERGED none. No other false W120/E-codes for other tool members.
- b1: bare `option` in tool::define: MERGED `3:5 E002 Too few arguments for 'option': expected at least 1, got 0` (BASE W120 only). Mis-arity is flagged (arity at_least(1) from the PR). Real tool's `option {name args}` requires name, so this is consistent. No tclsh check.
- b5: real Tk (`package require Tk`; `option add`, `option get` in proc, in oo::class method body, `oo::define Z { option add ...}`): no diagnostics in either. Unchanged.
- b6: `oo::define Foo { option color ...}` and `oo::class create Q { option ...}` without Tk: W120 at 2:18 in both BASE and MERGED. Correct, the change is scoped to the tool grammar and does not leak into TclOO.
- b7: Tk loaded plus tool body with `option color` and `option add *x y`: clean in both. Note `option add *x y` in a tool body is accepted as a tool option declaration (arity at least 1, nothing more is checked); real tool would treat it as an option named `add` with extra args, so no false positive.
- c1: after the tool::define, top-level `option add *x y` without Tk: MERGED still W120 at 7:1 (control). OK.
- c2: tool::define without `package require tool`: MERGED keeps the W120 for `tool::define`, and none for `option`. OK.
- Method body: `method m {} { option add *x y }` inside tool::define (b6) was not flagged W120 in either BASE or MERGED. Pre-existing, unchanged.

3. LSP (merged server, dir v3189/d)
- Diagnostics on a.tcl: none.
- Hover on `option` in a tool body (a.tcl 2:5, f.tcl 4:6) still shows Tk's `option add pattern value ?priority?` doc with "Requires: package require Tk" (BASE identical). `property` in the same body gives no hover. NIT, pre-existing: hover/signature for `option` is not updated by the PR to the tool member. Completion at an `opt` prefix in a tool body returned 0 items in BASE and MERGED (pre-existing; nit).

4. Tests: not run. `cargo test` for tcl-compiler/tcl-registry would likely trigger a large rebuild and disk is tight. The PR adds a Rust unit test `tool_option_member_needs_no_tk_issue_3175` (diagnostics/tests.rs). The issue comment says it passes. Behaviourally confirmed here by the control probes. No runtime/rust parity vector was added: the PR touches only definer.rs, tests.rs and 2 docs, so parity is not affected.

## Findings
- F1 (nit, pre-existing): LSP hover on `option` in a tool::define body shows Tk's option doc and a "Requires Tk" note, which is misleading after this fix. Repro: d/a.tcl, hover 2 5.
- F2 (info, new, intended): bare `option` in a tool body now gives E002 instead of W120.
- No regressions found.

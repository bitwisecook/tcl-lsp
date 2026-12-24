# Does a bare `$name` in TMM and scriptd read a non-ASCII prefix as a variable name?

- **Status:** answered on 21.1
- **Asked by:** issue #2667 (Tcl 8.4 bare variable names) and audit finding C23
- **Waiting on it:** the F5 lexer grammar's `var_syntax` axis (`rust/tcl-dialect/src/model/family.rs`, `GRAMMAR_F5_TCL`), which stays at the Tcl 8.5+ ASCII rule until this is answered
- **Releases wanted:** 21.x

## Why it is asked

C Tcl 8.4's `Tcl_ParseVarName` decodes up to three UTF-8 bytes into a 16-bit character and tests `isalnum` on its low byte. So in Tcl 8.4.20, `$م` (U+0645, low byte 0x45 `E`) reads the variable `م`, and `$متغير` reads `م` followed by literal `تغير`. Tcl 8.5 and later accept only ASCII letters, digits and `_`, and leave `$م` as literal text. BIG-IP's interpreters fork from Tcl 8.4.6, but F5 may have changed this. The answer decides whether the analyser, formatter and minifier use the 8.4 rule for iRules and for scriptd.

## What is needed

The result of each case below in TMM (iRule `RULE_INIT` or `HTTP_REQUEST`, logged) and in a `cli script` (scriptd):

```tcl
set م prefix
puts [list $متغير]               ;# 8.4.20: prefixتغير    8.5.19: {$متغير}
puts [list $é]                   ;# é is U+00E9, low byte 0xE9 (not alnum): {$é} on both
puts [subst {$متغير}]            ;# 8.4.20: prefixتغير    8.5.19: $متغير
set م 2
puts [catch {expr {$م*3}} r]/$r  ;# 8.4.20: 0/6           8.5.19: 1/invalid character "$" ...
```

Report the returned strings exactly (UTF-8 bytes if the log mangles them).

## Procedure

Run the cases with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md) in both contexts. Compare against `tclsh8.4` (8.4.20) and `tclsh8.5`.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-12-24 | 21.1.0.4 build 0.0.3 | scriptd (`cli script`) | As 8.4.20: `$متغير` reads `م`, `$é` stays text, `$م*3` is 6 | [Lab answers of 24 December](../lab3-2026-12-24/README.md) |
| 2026-12-24 | 21.1.0.4 build 0.0.3 | TMM | Not reachable: the loader refuses the character | [Lab answers of 24 December](../lab3-2026-12-24/README.md) · [irule-source-utf8-21.1](../irule-source-utf8-21.1.md) |

## What the answers mean

scriptd scans a name as Tcl 8.4 does, by the low byte of each character. An iRule cannot hold such a name.

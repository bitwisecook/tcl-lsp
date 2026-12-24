# How many hex digits does BIG-IP read after `\x`, and does the regular expression engine read the same number?

- **Status:** partly answered
- **Asked by:** [#3497](https://github.com/bitwisecook/tcl-lsp/issues/3497)
- **Waiting on it:** `EscapeSyntax::F5Tcl84` in `rust/tcl-dialect/src/grammar.rs`; "`\x` takes two digits" in `docs/design/f5/bigip-irule-parser-measurements.md`
- **Releases wanted:** 21.x only (owner decision, 28 November 2026)

## Why it is asked

Tcl 8.4 and 8.5 read every hex digit after `\x` and keep the low byte; 8.6 reads at most two. The optimiser folds
iRule text such as `"\x0d\x0aContent-Length: 0"`, so the count decides its result. The `f5-tcl` grammar reads two.

## What is needed

The bytes of each form below in TMM, `cli script`, iApp implementation and iCall. A stock `tclsh` does not answer it.

## Procedure

The script behind the answers below is not in the repository. This one covers the same forms, so that the check can be repeated; it
has not run on a BIG-IP. In the other contexts, run the body and write `$out` to a file.

```tcl
when RULE_INIT {
    set out {}
    foreach {name text} [list quoted "a\x20b" bare a\x20b subst [subst {a\x20b}] list [lindex {a\x20b} 0] \
            long "\x414243z" short "\x4z" octal "\1012"] {
        binary scan $text H* hex
        lappend out $name $hex
    }
    lappend out unicode [string length "\u00411"]
    lappend out re-braced [regexp {^\x61b$} ab]
    lappend out re-quoted [regexp "^\x61b$" ab]
    lappend out match [string match "\x61b" ab]
    log local0. $out
}
```

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-12-24 (reported) | 21.1.0.4 build 0.0.3 | TMM `RULE_INIT`, `cli script` | `"a\x20b"` (also unquoted, in `subst` and in a list element) → `61 20 62`; `"\x414243z"` → `41 34 32 34 33 7a`; `"\x4z"`, `"\u00411"` and `"\1012"` as tclsh 8.4.20; `regexp {^\x61b$} ab` → 0; `regexp "^\x61b$" ab` → 1; `string match "\x61b" ab` → 1 | Results only, in [#3497](https://github.com/bitwisecook/tcl-lsp/issues/3497); the script is not in the repository |

## What the answers mean

Words, list elements and `subst` take two digits. The regular expression engine reads its own escapes and takes all.

## Still open

- An evidence file with the exact script, from a repeat of the procedure.
- iApp implementation and iCall, which share the `f5-tcl` grammar and are assumed to agree.

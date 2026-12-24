# Does the rule loader accept a rule whose braced words touch (`{n}{`) and whose top-level declarations are joined with `;`?

- **Status:** answered on 21.1
- **Asked by:** issue #3352 and pull request #3388 (chunk 14 of the 2.2.8 backlog), board item L14.3
- **Waiting on it:** the `is_irules` branch that omits the space in `rust/tcl-lsp-core/src/minify.rs`, and the `;` that joins top-level commands there; `an_irule_gets_no_alias_variables` in `rust/tcl-lsp-core/tests/minify_tclsh_parity.rs`
- **Releases wanted:** 21.x only (owner decision, 28 November 2026)

## Why it is asked

Every tier of `tcl minify --dialect f5-irules` writes an iRule on one line. It leaves out the space between two braced
words, `proc p {n}{...}`, and joins the declarations with a semicolon, `};when HTTP_REQUEST {...}`. The code assumes that
BIG-IP accepts both. If the loader refuses either, a minified rule that has a `proc` or a second `when` cannot be loaded,
and the minifier must keep that space or that line end.

Already measured, and not asked again: `if {1}{...}` inside a body runs in TMM
([context-parity-tmm](../../tcl/bigip-bq-context-parity-tmm.md)); a bare top-level `set` is refused before the rule loader
([rule-loader-top-level-statements](rule-loader-top-level-statements.md)).

## What is needed

For each rule below, loaded alone, through tmsh (`load sys config merge`) and through REST: accepted, or the exact error
text. For an accepted rule, also its `/var/log/ltm` lines.

| Rule | What it isolates | If accepted, expected log |
|---|---|---|
| M0 | control: spaces and line ends kept | `BNMIN\|M0\|x` |
| M1 | `{n}{` after a top-level `proc` argument list | `BNMIN\|M1\|x` |
| M2 | `};when` after a `proc` | `BNMIN\|M2\|x` |
| M3 | `};when` after a `when` | `BNMIN\|M3\|a` and `BNMIN\|M3\|b` (order not asked) |
| M4 | `}{` in the bodies of `foreach`, `for` and `while` | `BNMIN\|M4\|ab\|01\|2` |
| M5 | M1 and M2 together, as the minifier writes them | `BNMIN\|M5\|x` |

Do not infer the top-level rows from `if {1}{...}` in a body, which another parser reads. Stock `tclsh` refuses `}{` with
`extra characters after close-brace`, so it does not answer this. An accepted load does not show that the `proc` runs;
the log line does.

## Procedure

M0:

```tcl
proc bnmin_p {n} {return $n}
when RULE_INIT {log local0. "BNMIN|M0|[call bnmin_p x]"}
```

M1:

```tcl
proc bnmin_p {n}{return $n}
when RULE_INIT {log local0. "BNMIN|M1|[call bnmin_p x]"}
```

M2:

```tcl
proc bnmin_p {n} {return $n};when RULE_INIT {log local0. "BNMIN|M2|[call bnmin_p x]"}
```

M3:

```tcl
when RULE_INIT priority 100 {log local0. "BNMIN|M3|a"};when RULE_INIT priority 200 {log local0. "BNMIN|M3|b"}
```

M4:

```tcl
when RULE_INIT {
set a "";foreach x {a b}{append a $x}
set b "";for {set i 0}{$i < 2}{incr i}{append b $i}
set c 0;while {$c < 2}{incr c}
log local0. "BNMIN|M4|$a|$b|$c"
}
```

M5:

```tcl
proc bnmin_p {n}{return $n};when RULE_INIT {log local0. "BNMIN|M5|[call bnmin_p x]"}
```

Run them with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md). `RULE_INIT` runs on every TMM at load, so no virtual server is needed.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-12-24 | 21.1.0.4 build 0.0.3 | TMM, `tmsh` | All six rules load and log the expected values | [Register answers](../lab3-2026-12-24/release-2.2.8/register-answers-2026-12-24.md) |
| 2026-12-24 | 21.1.0.4 build 0.0.3 | iControl REST | `proc p {n}{…}` is refused with `can't parse TCL script beginning with`; every other join loads | [Lab answers of 24 December](../lab3-2026-12-24/README.md) |

## What the answers mean

The minifier may write `};when` and a body straight after a braced word inside an event. It must keep the space between the argument list and the body of a top-level `proc`, or the rule cannot be loaded through REST (issue #3498).

## Still open

Other releases.

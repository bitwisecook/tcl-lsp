# Does TMM accept unique prefixes of built-in option words (`switch -g`, `lsearch -e`) and of `clock` and `string` subcommands?

- **Status:** answered on 21.1
- **Asked by:** issue #3324 and pull request #3388 (chunk 14 of the 2.2.8 backlog), board item L14.4; follows [BIGIP-NAME-016](bigip-name-016.md)
- **Waiting on it:** `min_abbrev` and `prefix_matching` in the specs of `rust/tcl-registry` as `tcl minify` reads them for iRules; `clock_subcommand_abbreviated_in_irules_dialect` in `rust/tcl-lsp-core/tests/minify_residual.rs`
- **Releases wanted:** 21.x only (owner decision, 28 November 2026)

## Why it is asked

`tcl minify --dialect f5-irules` writes the shortest unique prefix of a word that Tcl 8.4 accepts. The default tier does it
for subcommands (`clock se`, `string mat`, `info ex`), the aggressive tier for options too (`switch -g`, `lsearch -e`,
`lsort -int`). The code assumes that TMM reads them as Tcl 8.4 does, both in the rule loader, which checks some arguments
at load, and at run time. A word that either refuses must stay whole.

[BIGIP-NAME-016](bigip-name-016.md) measured `string len`, `namespace cur`, `info exi` and `array nam`, through `uplevel` on
a computed string, so the loader never saw them. No option word and no `clock` prefix is measured.

## What is needed

TMM `RULE_INIT`. First, whether the rule below loads. Then one line per label: the return code and the result. If the
loader refuses the rule, record its message, take out the line it names and load again until it is accepted; the refused
labels are part of the answer.

Expected values, from this rule run in `tclsh8.4` (8.4.20) with stand-ins for `when` and `log`:

| Label | Return code | Result |
|---|---|---|
| `sw-e` | `0` | `hit` |
| `sw-g` | `0` | `hit` |
| `sw-r` | `0` | `hit` |
| `ls-e` | `0` | `1` |
| `ls-g` | `0` | `1` |
| `so-int` | `0` | `3 2 1` |
| `so-u` | `0` | `a b` |
| `so-inde` | `0` | `{a 2} {b 1}` |
| `cl-se` | `0` | `1` |
| `cl-f` | `0` | `1970` |
| `cl-sc` | `0` | `0` |
| `in-ex` | `0` | `1` |
| `ar-e` | `0` | `0` |
| `st-le` | `0` | `3` |
| `st-tol` | `0` | `abc` |
| `st-ra` | `0` | `ab` |
| `st-co` | `0` | `0` |
| `st-e` | `0` | `1` |
| `st-mat` | `0` | `1` |
| `st-f` | `0` | `1` |

Any other value, or a refusal, means that the word must not be shortened in an iRule. Do not infer an option word from a
subcommand, and do not take the answer from `tclsh`.

## Procedure

The words are written straight into the body, not through `eval`, so that the loader sees them:

```tcl
when RULE_INIT {
    log local0. "OPTW|sw-e|[catch {switch -e -- b {b {list hit}}} r]|$r"
    log local0. "OPTW|sw-g|[catch {switch -g -- abc {a* {list hit}}} r]|$r"
    log local0. "OPTW|sw-r|[catch {switch -r -- abc {^a {list hit}}} r]|$r"
    log local0. "OPTW|ls-e|[catch {lsearch -e {a b} b} r]|$r"
    log local0. "OPTW|ls-g|[catch {lsearch -g {a b} b*} r]|$r"
    log local0. "OPTW|so-int|[catch {lsort -int -de {1 3 2}} r]|$r"
    log local0. "OPTW|so-u|[catch {lsort -u {b a b}} r]|$r"
    log local0. "OPTW|so-inde|[catch {lsort -inde 0 {{b 1} {a 2}}} r]|$r"
    log local0. "OPTW|cl-se|[catch {expr {[clock se] > 1000000000}} r]|$r"
    log local0. "OPTW|cl-f|[catch {clock f 0 -f %Y -g 1} r]|$r"
    log local0. "OPTW|cl-sc|[catch {clock sc 1970-01-01 -gmt 1} r]|$r"
    log local0. "OPTW|in-ex|[catch {info ex r} r]|$r"
    log local0. "OPTW|ar-e|[catch {array e none} r]|$r"
    log local0. "OPTW|st-le|[catch {string le abc} r]|$r"
    log local0. "OPTW|st-tol|[catch {string tol ABC} r]|$r"
    log local0. "OPTW|st-ra|[catch {string ra abc 0 1} r]|$r"
    log local0. "OPTW|st-co|[catch {string co -nocase A a} r]|$r"
    log local0. "OPTW|st-e|[catch {string e -length 1 ab ac} r]|$r"
    log local0. "OPTW|st-mat|[catch {string mat -nocase A* abc} r]|$r"
    log local0. "OPTW|st-f|[catch {string f b abc} r]|$r"
}
```

Run it with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md); no virtual server is needed.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-12-24 | 21.1.0.4 build 0.0.3 | TMM, `tmsh` | A shortened `lsearch` option is refused at load (`invalid switch: "-e"`). The other 18 labels give return code 0 and the expected value | [Register answers](../lab3-2026-12-24/release-2.2.8/register-answers-2026-12-24.md) |

## What the answers mean

An `lsearch` option must stay whole in an iRule (issue #3490). The other tested prefixes may be written.

## Still open

Other releases, and option words that were not tested.

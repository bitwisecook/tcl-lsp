# What does `format %c` of negative and large values produce under TMM and scriptd?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q27
- **Waiting on it:** `docs/design/registry/model/370-dialect-grammars.md`; the constant folder for F5 profiles
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

The folder and the dialect grammars use stock-Tcl answers for F5.

## What is needed

The expressions in each F5 context and on-box tclsh.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM, cli, iApp, iCall | `-1` → 2 characters `ffbf`, `-127` → `fe81`, `-383` → `fa81`, `65536` → `fd`, `256` → `00` (low bytes of each character; same in all four F5 contexts). | [format-c-negative](../../tcl/bigip-bq-format-c-negative.md) · [format-clock-expr-cli](../../tcl/bigip-bq-format-clock-expr-cli.md) |
| 2026-11-28 | tclsh 8.4.13 / 8.5.13 | on-box tclsh | negative values give one character (`fd`). | [format-clock-expr-tclsh84](../../tcl/bigip-bq-format-clock-expr-tclsh84.md) |

All evidence files for this question:

- [format-c-negative](../../tcl/bigip-bq-format-c-negative.md)
- [format-clock-expr-cli](../../tcl/bigip-bq-format-clock-expr-cli.md)
- [format-clock-expr-iapp](../../tcl/bigip-bq-format-clock-expr-iapp.md)
- [format-clock-expr-icall](../../tcl/bigip-bq-format-clock-expr-icall.md)
- [format-clock-expr-tclsh84](../../tcl/bigip-bq-format-clock-expr-tclsh84.md)
- [format-clock-expr-tclsh85](../../tcl/bigip-bq-format-clock-expr-tclsh85.md)
- [format-clock-expr-tmm](../../tcl/bigip-bq-format-clock-expr-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q27:

```markdown
- **Q27. `format %c` of a negative value under `tmm`.** It gives two characters (`fe81`) where tclsh 8.4.20 gives one. Measure it on each K5902 line. **Open**, for a lab probe ([370](../../design/registry/model/370-dialect-grammars.md)).
```


## What the answers mean

F5's 8.4.6 encodes negative `%c` operands as two characters; stock 8.4.13 does not. The folder needs an F5 row.

## Still open

17.1.x, 17.5.x.

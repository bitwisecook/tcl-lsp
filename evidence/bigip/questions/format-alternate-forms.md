# What do `format %#x 0` and `format %#o 8` print?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q29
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM, cli, iApp, iCall, tclsh 8.4 | `%#x 0` → `0`, `%#o 8` → `010`, `%#o 0` → `0`, `%#x 255` → `0xff`. | [format-alternate-forms](../../tcl/bigip-bq-format-alternate-forms.md) · [format-clock-expr-iapp](../../tcl/bigip-bq-format-clock-expr-iapp.md) |
| 2026-11-28 | tclsh 8.5.13 | on-box tclsh | `%#x 0` → `0x0`. | [format-clock-expr-tclsh85](../../tcl/bigip-bq-format-clock-expr-tclsh85.md) |

All evidence files for this question:

- [format-alternate-forms](../../tcl/bigip-bq-format-alternate-forms.md)
- [format-clock-expr-iapp](../../tcl/bigip-bq-format-clock-expr-iapp.md)
- [format-clock-expr-tclsh85](../../tcl/bigip-bq-format-clock-expr-tclsh85.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q29:

```markdown
- **Q29. Alternate forms.** What do `format %#x 0` and `format %#o 8` print on the appliance? **Open**, for a lab probe ([370](../../design/registry/model/370-dialect-grammars.md)).
```


## What the answers mean

F5 matches 8.4 (C99 behaviour), not 8.5.

## Still open

17.1.x, 17.5.x.

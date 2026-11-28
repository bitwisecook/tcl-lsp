# Do `clock add`, `clock format %Ez` and `clock scan -format` exist on the appliance?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q30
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM, cli, iApp, iCall | `clock add`, `clock milliseconds`, `clock microseconds` → `bad option` (only clicks, format, scan, seconds); `clock scan -format` → `bad switch`; `%Ez` → `+0000`. | [clock-forms](../../tcl/bigip-bq-clock-forms.md) · [format-clock-expr-icall](../../tcl/bigip-bq-format-clock-expr-icall.md) |

All evidence files for this question:

- [clock-forms](../../tcl/bigip-bq-clock-forms.md)
- [format-clock-expr-icall](../../tcl/bigip-bq-format-clock-expr-icall.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q30:

```markdown
- **Q30. `clock` on the appliance.** Check `clock add`, `clock format %Ez` and `clock scan -format`. **Open**, for a lab probe ([370](../../design/registry/model/370-dialect-grammars.md)).
```


## What the answers mean

The 8.4 `clock`; the 8.5 forms do not exist in any F5 context.

## Still open

17.1.x, 17.5.x.

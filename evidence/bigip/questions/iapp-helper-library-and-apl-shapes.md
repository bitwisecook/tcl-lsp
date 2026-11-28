# How is the `iapp` helper library included, what variable shape does an APL table produce, and is there a `macro` section?

- **Status:** partly answered
- **Asked by:** `docs/work/name-handling/plan.md` Q22; `experiments/name-handling/apl-source-variable-geometry/f5-questions.md` rows Simple and Nested table
- **Waiting on it:** 361; `BigIpExecutionContext::IAppImplementation` APL variable model
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

The APL variable convention (`section__field`) is modelled but unmeasured.

## What is needed

A template with one string field and one two-column table, values supplied on service creation; read every spelling.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | `iapp` 1.5.3 is already present (19 `iapp::` commands) without `package require`. A string field is the global `::basic__addr` (also readable as `basic__addr` and `:::basic__addr` from the implementation's global frame). A table is one global scalar `::ssl__members` holding a list of rows, each row a braced `column value` block; no `::ssl__members__port` exists. `::macro_definition` is empty. | [iapp-apl-variable-shapes](../../tcl/bigip-bq-iapp-apl-variable-shapes.md) |

All evidence files for this question:

- [iapp-apl-variable-shapes](../../tcl/bigip-bq-iapp-apl-variable-shapes.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q22:

```markdown
- **Q22. The `f5.iapp` helper library.** Find its versions and how it is included, the variable shape a presentation table produces, and whether any template has a `macro` section. Probe together with Q12. **Open**, for a lab probe ([361](../../design/registry/model/361-spectcl-f5-iapps-tmsh.md)).
```


## What the answers mean

Tables are list-valued scalars, not arrays or flattened names.

## Still open

`$`-operand forms (`${:basic__addr}`), the other APL rows (see the APL question), `macro` sections, other releases.

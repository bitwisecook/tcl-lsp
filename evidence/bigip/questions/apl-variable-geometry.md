# How do APL presentation fields become Tcl variables in the iApp implementation?

- **Status:** partly answered
- **Asked by:** `experiments/name-handling/apl-source-variable-geometry/f5-questions.md`
- **Waiting on it:** the dotted-name/double-underscore convention in the APL model
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

See the source item named in **Asked by**; its text is the full question.

## What is needed

The observations the source item lists, in TMM unless it names another context.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Rows Simple and Nested table: see the helper-library question. | [iapp-apl-variable-shapes](../../tcl/bigip-bq-iapp-apl-variable-shapes.md) |

All evidence files for this question:

- [iapp-apl-variable-shapes](../../tcl/bigip-bq-iapp-apl-variable-shapes.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `experiments/name-handling/apl-source-variable-geometry/f5-questions.md`:

```markdown
# BIG-IP APL publication questions

Moved on 2026-11-28 to [`evidence/bigip/questions/apl-variable-geometry.md`](../../../evidence/bigip/questions/apl-variable-geometry.md), which keeps this file's original text, the answers and their evidence. BIG-IP questions are asked and answered only under `evidence/bigip/` ([how](../../../evidence/bigip/README.md)).
```


## What the answers mean

The answers speak for themselves; no interpretation beyond them.

## Still open

The `$` operand forms; rows Existing underscores, Punctuation, Repeated declaration, Namespace context, Source roles; negative controls.

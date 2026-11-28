# What parameter names does `info args` report for quoted, defaulted and escaped formal lists?

- **Status:** answered on 21.1
- **Asked by:** `experiments/name-handling/f5/questions/`original-formal-name-source.md
- **Waiting on it:** formal-name decoding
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM, cli, iApp, iCall | `{first as third}`, `{other last}`, `{first second}`, `{as value extra}`; a repeated definition replaces the command. Same as tclsh 8.4/8.5. Refused at load in the tmsh contexts (`proc ::p redefines proc ::p`, `Procs must have names`); hex-carried copies ran. | [f5q-original-formal-name-source-tmm](../../tcl/bigip-bq-f5q-original-formal-name-source-tmm.md) · [f5q-original-formal-name-source-iapp](../../tcl/bigip-bq-f5q-original-formal-name-source-iapp.md) · [f5q-original-formal-name-source-iapp-hex](../../tcl/bigip-bq-f5q-original-formal-name-source-iapp-hex.md) |

All evidence files for this question:

- [f5q-original-formal-name-source-cli](../../tcl/bigip-bq-f5q-original-formal-name-source-cli.md)
- [f5q-original-formal-name-source-cli-hex](../../tcl/bigip-bq-f5q-original-formal-name-source-cli-hex.md)
- [f5q-original-formal-name-source-iapp](../../tcl/bigip-bq-f5q-original-formal-name-source-iapp.md)
- [f5q-original-formal-name-source-iapp-hex](../../tcl/bigip-bq-f5q-original-formal-name-source-iapp-hex.md)
- [f5q-original-formal-name-source-icall](../../tcl/bigip-bq-f5q-original-formal-name-source-icall.md)
- [f5q-original-formal-name-source-icall-hex](../../tcl/bigip-bq-f5q-original-formal-name-source-icall-hex.md)
- [f5q-original-formal-name-source-tclsh8.4](../../tcl/bigip-bq-f5q-original-formal-name-source-tclsh8.4.md)
- [f5q-original-formal-name-source-tclsh8.5](../../tcl/bigip-bq-f5q-original-formal-name-source-tclsh8.5.md)
- [f5q-original-formal-name-source-tmm](../../tcl/bigip-bq-f5q-original-formal-name-source-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `experiments/name-handling/f5/questions/original-formal-name-source.md`:

```markdown
# F5 original formal-name source forms

Moved on 2026-11-28 to [`evidence/bigip/questions/original-formal-name-source.md`](../../../../evidence/bigip/questions/original-formal-name-source.md), which keeps this file's original text, the answers and their evidence. BIG-IP questions are asked and answered only under `evidence/bigip/` ([how](../../../../evidence/bigip/README.md)).
```


## What the answers mean

The tmsh contexts' load-time checker refuses redefinition and non-proc top-level code in a way the interpreter does not.

## Still open

Nothing for 21.x.

# Can `set`/`incr`/`foreach`/`dict with` read and write the empty name and a literal `{$name}`?

- **Status:** answered on 21.1
- **Asked by:** `experiments/name-handling/f5/questions/`ssa-empty-read-write-names.md
- **Waiting on it:** the SSA builder's empty and literal-dollar names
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM, cli, iApp, iCall | `empty_incr` 5; `empty_foreach` VALUE; `literal_dollar_foreach` VALUE; both `dict with` cases `invalid command name "dict"` (no `dict` in any F5 context). Matches tclsh 8.4.13; 8.5.13 also answers the `dict with` cases (VALUE). The unchanged source was refused at load in `cli script` and iCall; hex-carried copies ran. | [f5q-ssa-empty-read-write-names-tmm](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-tmm.md) · [f5q-ssa-empty-read-write-names-iapp](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-iapp.md) · [f5q-ssa-empty-read-write-names-cli-hex](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-cli-hex.md) |

All evidence files for this question:

- [f5q-ssa-empty-read-write-names-cli](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-cli.md)
- [f5q-ssa-empty-read-write-names-cli-hex](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-cli-hex.md)
- [f5q-ssa-empty-read-write-names-iapp](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-iapp.md)
- [f5q-ssa-empty-read-write-names-iapp-hex](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-iapp-hex.md)
- [f5q-ssa-empty-read-write-names-icall](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-icall.md)
- [f5q-ssa-empty-read-write-names-icall-hex](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-icall-hex.md)
- [f5q-ssa-empty-read-write-names-tclsh8.4](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-tclsh8.4.md)
- [f5q-ssa-empty-read-write-names-tclsh8.5](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-tclsh8.5.md)
- [f5q-ssa-empty-read-write-names-tmm](../../tcl/bigip-bq-f5q-ssa-empty-read-write-names-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `experiments/name-handling/f5/questions/ssa-empty-read-write-names.md`:

```markdown
# F5 literal and empty variable read/write names

Moved on 2026-11-28 to [`evidence/bigip/questions/ssa-empty-read-write-names.md`](../../../../evidence/bigip/questions/ssa-empty-read-write-names.md), which keeps this file's original text, the answers and their evidence. BIG-IP questions are asked and answered only under `evidence/bigip/` ([how](../../../../evidence/bigip/README.md)).
```


## What the answers mean

The answers speak for themselves; no interpretation beyond them.

## Still open

Nothing for 21.x.

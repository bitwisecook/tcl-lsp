# Where are BIG-IP answers filed?

- **Status:** answered (owner decision 2026-11-28)
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 8
- **Waiting on it:** every answer
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

Returned blocks were filed under `experiments/name-handling/f5/` and converted evidence under `evidence/tcl/`.

## What is needed

A decision.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | n/a | n/a | Owner: one place for questions, answers as evidence files. Questions are `evidence/bigip/questions/`, Tcl answers `evidence/tcl/bigip-*.md`, other appliance answers `evidence/bigip/`. | [README](../README.md) |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 8:

```markdown
8. **Filing.** This document files returned blocks under
   `experiments/name-handling/f5/` and converted evidence under
   `evidence/tcl/`. Confirm that split, or name the single place wanted.
```


## What the answers mean

The answers speak for themselves; no interpretation beyond them.

## Still open

Nothing.

# Should the tmsh, iApp and iCall contexts get their own rule for relative `proc` placement now?

- **Status:** needs an owner decision
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 4
- **Waiting on it:** the naming layer's per-context rules
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Measured and not Tcl 8.4.

## What is needed

A decision: now, or after a second release.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

None yet.

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 4:

```markdown
4. **Relative `proc` placement in tmsh, iApp and iCall** is measured and is not
   Tcl 8.4. Should those contexts get their own rule now, or wait for a second
   release?
```


## What the answers mean

The answers speak for themselves; no interpretation beyond them.

## Still open

The owner's decision.

# Which BIG-IP releases must be covered, and is one result per release enough?

- **Status:** needs an owner decision
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 2
- **Waiting on it:** every question here
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

Everything on record is 21.1.0.1; only a 21.1 VE exists on the lab host `tank`.

## What is needed

A decision. The plan already pins K5902 releases and 17.1.x, 17.5.x, 21.1.x for live coverage (Q1, owner decision 26 November 2026).

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

None yet.

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 2:

```markdown
2. **Which BIG-IP releases must be covered**, and is one result per release
   enough or is it needed per build? Everything on record is 21.1.0.1.
```


## What the answers mean

The answers speak for themselves; no interpretation beyond them.

## Still open

Per-build or per-release; a 17.1 and a 17.5 lab unit.

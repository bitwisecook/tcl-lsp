# Which BIG-IP releases must be covered, and is one result per release enough?

- **Status:** answered (owner decision 2026-11-28)
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 2
- **Waiting on it:** every question here
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Everything on record is 21.1.0.1; only a 21.1 VE exists on the lab host `tank`.

## What is needed

A decision. The plan pinned K5902 releases and 17.1.x, 17.5.x, 21.1.x for live coverage (Q1, owner decision 26 November 2026).

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | n/a | n/a | Owner: only 21.x matters for now. Answers on 21.1.0.1 build 0.0.26 close a question for now; 17.1.x and 17.5.x are out of scope. | this file |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 2:

```markdown
2. **Which BIG-IP releases must be covered**, and is one result per release
   enough or is it needed per build? Everything on record is 21.1.0.1.
```


## What the answers mean

This narrows the plan's Q1 coverage (17.1.x, 17.5.x, 21.1.x) to 21.x until the owner says otherwise.

## Still open

Whether one 21.x build is enough per question; other 21.x builds when they ship.

# For each release, which commands (per invocation form) does the loader accept in which events, and which only with a warning?

- **Status:** partly answered
- **Asked by:** `docs/work/name-handling/plan.md` Q15
- **Waiting on it:** 360 section 8 (the 120 pairs); per-event availability in the registry
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

Per-form availability comes from unmeasured tables; 360 section 8 measured only 120 pairs.

## What is needed

The command × event matrix from the per-form facts, warnings recorded separately, per release.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-20 | 21.1.0.1 build 0.0.26 | rule loader | Every documented bare command in every documented event (`scripts/dev/bigip-probes/results/21.1-event-matrix.json`, method `open-questions/evmatrix.py`); invalid and invalid-warn cells recorded. | [`results/21.1-event-matrix.json`](../../../scripts/dev/bigip-probes/results/21.1-event-matrix.json) |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q15:

```markdown
- **Q15. The command × event compile matrix per release.** Generate the matrix from the facts per form, extending 360 §8's 120 pairs. Record warnings separately. **Open**, for a lab probe ([360](../../design/registry/model/360-spectcl-f5-integration.md)).
```


## What the answers mean

21.1 has the bare-command matrix. Form-level (subcommand and argument) cells and other releases are not measured.

## Still open

Per-form cells; 17.1.x and 17.5.x.

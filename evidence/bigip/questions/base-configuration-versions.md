# Is 17.1 the only base-configuration version, and how are other versions added?

- **Status:** answered (owner decision recorded in the plan)
- **Asked by:** `docs/work/name-handling/plan.md` Q3
- **Waiting on it:** items 107, 111, 118 and 119 and the definition audit (see the plan)
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Recorded in the plan before this directory existed; the full question and decision are in the linked documents.

## What is needed

See the linked documents.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-23 | 21.1.0.1 build 0.0.26 | see documents | Answered in the plan | [Snapshot decision](../../../docs/work/name-handling/evidence/bigip-data-provenance.md#q3-release-snapshots) · [Measured default fields](../tmsh-21.1-name-handling.md#shipped-and-effective-defaults) |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q3:

```markdown
- **Q3. Versions.** Is 17.1 the only base-configuration version, and how should other versions (15.x, 16.x, 17.5, 21.x) be added: per-version tables, deltas, or a version column?

  **Answered.** 17.1 is the sole embedded base-object snapshot. On the 21.1 appliance both SSL defaults match the existing 21.1 profile override. The embedded base-object snapshot is a separate dataset. Capture by exact release/build, then ship deterministic deltas or derived version intervals. Keep 15.1 and 16.1 as historical coverage and label fallback values. [Snapshot decision](evidence/bigip-data-provenance.md#q3-release-snapshots) · [Measured default fields](../../../evidence/bigip/tmsh-21.1-name-handling.md#shipped-and-effective-defaults)
```


## What the answers mean

The plan's answer stands; this file only gives it a stable home.

## Still open

[21.1 base objects](21-1-shipped-base-objects.md)
and [21.1 profile defaults](21-1-shipped-profile-defaults.md).

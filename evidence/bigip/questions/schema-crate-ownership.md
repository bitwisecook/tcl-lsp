# Which crate owns the BIG-IP configuration schema and which consumers own which facts?

- **Status:** answered (owner decision recorded in the plan)
- **Asked by:** `docs/work/name-handling/plan.md` Q4
- **Waiting on it:** items 107, 111, 118 and 119 and the definition audit (see the plan)
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

Recorded in the plan before this directory existed; the full question and decision are in the linked documents.

## What is needed

See the linked documents.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-23 | 21.1.0.1 build 0.0.26 | see documents | Answered in the plan | [Ownership and dependency direction](../../../docs/work/name-handling/evidence/bigip-data-provenance.md#q4-ownership) |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q4:

```markdown
- **Q4. Ownership and placement.** Should the BIG-IP configuration schema (about 176,000 lines in `bigip/`, `base_objects/`, `profile_defaults/`, `f5/`) become its own data crate, and is `tcl-bigip`'s model generated from it or is the registry generated from `tcl-bigip`? Which of `tcl-bigip`, `tcl-bigip-query`, `bigip-report-gen` and `f5-xc` own which facts (object graph, partition rules, monitor expressions, event order, profile requirements)?

  **Answered.** Use a dedicated configuration-schema data crate and generate `tcl-bigip` model projections from it. `tcl-bigip` owns SCF semantics, scoped names, typed monitor expressions and the actual device graph. Query, report and XC own their projections. The registry owns iRules event order, phases and profile requirements. [Ownership and dependency direction](evidence/bigip-data-provenance.md#q4-ownership)
```


## What the answers mean

The plan's answer stands; this file only gives it a stable home.

## Still open

Nothing for this directory.

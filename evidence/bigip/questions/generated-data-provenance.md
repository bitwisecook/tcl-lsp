# Where did the BIG-IP generated tables come from, and can their generators be recovered?

- **Status:** answered (owner decision recorded in the plan)
- **Asked by:** `docs/work/name-handling/plan.md` Q2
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
| 2026-11-23 | 21.1.0.1 build 0.0.26 | see documents | Answered in the plan | [Provenance by artifact](../../../docs/work/name-handling/evidence/bigip-data-provenance.md#q2-table-and-generator-provenance) |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q2:

```markdown
- **Q2. Generated data with no generator.** Where did `base_objects/generated_{objects,names}.rs` (a 17.1 base-configuration snapshot), `bigip/references.rs`, `profile_defaults/generated.rs`, `events/event_props_table.rs`, `profiles/profile_table.rs`, `event_facts/generated.rs` and `tcl-bigip/src/model/gen/` come from (tool, inputs, BIG-IP version)? Can the generators be recovered or rewritten, or should these become hand-maintained data with schema checks?

  **Answered.** Git history recovered the original model generator and an earlier profile-default generator, with their inputs. The base object snapshot is 17.1, and the reference edges and event categories entered in #796. The provenance table records which exact emitters and inputs are still unavailable, and which data should be generated or authored and checked. Use private vendor captures as data points for independently authored evidence. [Provenance by artifact](evidence/bigip-data-provenance.md#q2-table-and-generator-provenance)
```


## What the answers mean

The plan's answer stands; this file only gives it a stable home.

## Still open

[21.1 base objects](21-1-shipped-base-objects.md),
[21.1 profile defaults](21-1-shipped-profile-defaults.md) and
[21.1 reference edge evidence](21-1-reference-edge-evidence.md).

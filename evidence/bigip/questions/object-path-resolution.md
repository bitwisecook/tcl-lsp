# How do relative and absolute object names in iRules resolve across partitions and object families?

- **Status:** partly answered
- **Asked by:** `experiments/name-handling/f5/questions/`object-path-resolution.md
- **Waiting on it:** the local object-name matching policies (`tcl-bigip::object_names`)
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The matching policies are authored, not measured.

## What is needed

The request's nine rows, each with load, attach and reached run-time result.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | rule loader | Load and reference tracking for pools only: see the partition-reference question. | [rule-partition-references-21.1](../rule-partition-references-21.1.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | attach + TMM traffic | Relative `pool` names resolve against the attaching virtual server's partition, then `/Common`, regardless of the rule's own partition; another partition's pool is refused at attach. | [object-path-runtime-partitions](../../tcl/bigip-bq-object-path-runtime-partitions.md) |

All evidence files for this question:

- [object-path-runtime-partitions](../../tcl/bigip-bq-object-path-runtime-partitions.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `experiments/name-handling/f5/questions/object-path-resolution.md`:

```markdown
# BIG-IP object path resolution questions

Moved on 2026-11-28 to [`evidence/bigip/questions/object-path-resolution.md`](../../../../evidence/bigip/questions/object-path-resolution.md), which keeps this file's original text, the answers and their evidence. BIG-IP questions are asked and answered only under `evidence/bigip/` ([how](../../../../evidence/bigip/README.md)).
```


## What the answers mean

The answers speak for themselves; no interpretation beyond them.

## Still open

Nested folders, repeated slashes and colons; monitors, nodes, profiles, GTM and certificates; `:port` and IPv6 operands.

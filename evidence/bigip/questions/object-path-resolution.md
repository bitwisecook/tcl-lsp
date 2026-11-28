# How do relative and absolute object names in iRules resolve across partitions and object families?

- **Status:** answered on 21.1 for pools, data groups, snatpools, monitors and profiles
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | rule loader | Spellings: names cannot contain `:`; tmsh normalises `//Common//x` at creation but a rule's absolute reference is matched exactly (`//Common/x`, `/Common//x`, trailing `/`, `:80` refused); `Common/x` without a leading slash is treated as relative; `node` takes only an address; `SSL::profile` names are never checked at load. | [object-path-spellings-21.1](../object-path-spellings-21.1.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | attach + TMM traffic, tmsh | From a virtual server and rule in `/TenantA/sub`: relative `pool` and `class` names search `/TenantA/sub`, then the parent `/TenantA`, then `/Common`; an absolute `/TenantA/w_parent` and `/Common/dg_here` are honoured exactly; an absolute path into a partition that lacks the object is refused at rule load (`Unable to find pool (/TenantB/w_suffix)`), not resolved by suffix; a relative snatpool is accepted at attach. tmsh property references follow the same walk: `monitor bnc_mon` from `/TenantA/sub` stored `/TenantA/bnc_mon`, and a relative profile picked `/TenantA/bnc_http`, then `/Common/bnc_http` once the tenant copy was deleted. | [object-path-nested-folders-and-families](../../tcl/bigip-bq-object-path-nested-folders-and-families.md) |

All evidence files for this question:

- [object-path-nested-folders-and-families](../../tcl/bigip-bq-object-path-nested-folders-and-families.md)
- [object-path-runtime-partitions](../../tcl/bigip-bq-object-path-runtime-partitions.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `experiments/name-handling/f5/questions/object-path-resolution.md`:

```markdown
# BIG-IP object path resolution questions

Moved on 2026-11-28 to [`evidence/bigip/questions/object-path-resolution.md`](../../../../evidence/bigip/questions/object-path-resolution.md), which keeps this file's original text, the answers and their evidence. BIG-IP questions are asked and answered only under `evidence/bigip/` ([how](../../../../evidence/bigip/README.md)).
```


## What the answers mean

Relative names in iRules and in tmsh properties are resolved by the same folder walk from the referencing virtual server's folder: the folder, each parent up to the partition root, then `/Common`. Absolute names are exact and are checked at rule load; relative ones only at attach.

## Still open

Certificate-key references and GTM (not provisioned on this unit); `:port` and IPv6 operands are covered by the address-grammar evidence (`evidence/bigip/tmsh-21.1-address-grammars.md`).

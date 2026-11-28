# Which crate owns partition paths, route domains, IPv6 forms and tilde encoding?

- **Status:** answered (owner decision recorded in the plan)
- **Asked by:** `docs/work/name-handling/plan.md` Q8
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
| 2026-11-23 | 21.1.0.1 build 0.0.26 | see documents | Answered in the plan | [Consumers and ownership](../../../docs/work/name-handling/evidence/bigip-language-and-release.md#q8-partition-paths-addresses-and-transport-encoding) · [Address grammars](../tmsh-21.1-address-grammars.md) |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q8:

```markdown
- **Q8. Names and partitions.** One rule for `/Partition/folder/name`, `~Common~name`, route-domain suffixes `%N`, IPv6 forms and the `(no partition)` rendering: which crate owns it, and which consumers must move to it?

  **Answered.** Make `tcl-bigip::object_names` the path and partition owner, `tcl-bigip::value` the typed address/service owner and iControl REST the tilde-encoding boundary. The appliance accepts `:port` on the tested qualified node names and `.port` on the tested IPv6 literal with a route domain. Render `(no partition)` in summaries from an absent partition. [Consumers and ownership](evidence/bigip-language-and-release.md#q8-partition-paths-addresses-and-transport-encoding) · [Name and address cases](../../../evidence/bigip/tmsh-21.1-name-handling.md#names-route-domains-and-services) · [21.1 address grammar evidence](../../../evidence/bigip/tmsh-21.1-address-grammars.md)
```


## What the answers mean

The plan's answer stands; this file only gives it a stable home.

## Still open

Nothing for this directory.

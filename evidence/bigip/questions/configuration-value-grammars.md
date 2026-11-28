# Is the monitor-expression grammar complete, and which other configuration values need typed parsers?

- **Status:** answered (owner decision recorded in the plan)
- **Asked by:** `docs/work/name-handling/plan.md` Q7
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
| 2026-11-23 | 21.1.0.1 build 0.0.26 | see documents | Answered in the plan | [Parser comparison](../../../docs/work/name-handling/evidence/bigip-language-and-release.md#q7-configuration-value-grammars) · [Loader cases](../tmsh-21.1-name-handling.md#monitor-rules) |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q7:

```markdown
- **Q7. Monitor and other value grammars.** Is `value::monitor_expression` complete for every monitor rule form (`and`, `min N of {…}`, quoted names, partitions), and which other configuration value grammars (persistence, iRule priority, pool member and address forms, route domains) need typed parsers instead of word splitting?

  **Answered.** The monitor parser needs quote decoding, complete consumption and threshold validation. TMSH accepts both references in an `and` chain and a list of references in `min N of`. A literal `and` inside that list was looked up as a monitor name. Reuse typed persistence, member, address and route-domain values and the shared iRule priority reader. [Parser comparison](evidence/bigip-language-and-release.md#q7-configuration-value-grammars) · [Loader cases](../../../evidence/bigip/tmsh-21.1-name-handling.md#monitor-rules)
```


## What the answers mean

The plan's answer stands; this file only gives it a stable home.

## Still open

Nothing for this directory.

# Where should iRules taint sources, sinks and credential arguments live?

- **Status:** answered (owner decision recorded in the plan)
- **Asked by:** `docs/work/name-handling/plan.md` Q9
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
| 2026-11-23 | 21.1.0.1 build 0.0.26 | see documents | Answered in the plan | [Registry placement](../../../docs/work/name-handling/evidence/bigip-language-and-release.md#q9-taint-and-credentials) |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q9:

```markdown
- **Q9. Taint and security facts.** Where should iRules taint sources and sinks, sensitive headers and credential arguments live (spec subcommand fields, spec-level lists or a separate table), given they are duplicated today?

  **Answered.** Keep taint and credential operand roles on resolved invocation forms in the registry, with a shared sensitive header classification. The Authorization read and implicit writes demonstrate why the effect and name/value positions must come from the selected form. [Registry placement](evidence/bigip-language-and-release.md#q9-taint-and-credentials) · [Header results](../../../evidence/tcl/bigip-name-handling-tls-http.md)
```


## What the answers mean

The plan's answer stands; this file only gives it a stable home.

## Still open

Nothing for this directory.

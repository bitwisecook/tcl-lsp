# What stands in for tclsh when checking iRules and BIG-IP definitions, and which releases must be covered?

- **Status:** answered (owner decision recorded in the plan)
- **Asked by:** `docs/work/name-handling/plan.md` Q1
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
| 2026-11-23 | 21.1.0.1 build 0.0.26 | see documents | Answered in the plan | [Oracle and coverage](../../../docs/work/name-handling/evidence/bigip-language-and-release.md#q1-oracle-and-release-coverage) · [21.1 TMSH checks](../tmsh-21.1-name-handling.md) |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q1:

```markdown
- **Q1. Oracle.** What can stand in for tclsh when checking iRules and BIG-IP definitions: a BIG-IP VE or lab system (`tmsh`, iRule compile and `test`/`fakeCMP`), F5 clouddocs scrapes (the 999 iRules specs cite clouddocs URLs), captured validation output, or customer configurations? Which BIG-IP versions must be covered, and how are per-version differences recorded?

  **Answered.** Use live TMSH validation and iRule compilation for acceptance and actual TMM flows for runtime behaviour. Use the separately extracted checker as an offline compile oracle. Pin 17.1.x, 17.5.x and 21.1.x for live coverage. Use versioned F5 sources and captured validation for historical rows, and record build, module, profile, context and outcome for every measured row. Treat `fakeCMP` as a local regression tool and customer configurations as corpus inputs. [Oracle and coverage](evidence/bigip-language-and-release.md#q1-oracle-and-release-coverage) · [21.1 TMSH checks](../../../evidence/bigip/tmsh-21.1-name-handling.md) · [Offline checker cross-check](../../../evidence/bigip/tmsh-21.1-name-handling.md#offline-checker-cross-check) · [21.1 TMM flow](../../../evidence/tcl/bigip-name-handling-tls-http.md)
```


## What the answers mean

The plan's answer stands; this file only gives it a stable home.

## Still open

Nothing for this directory.

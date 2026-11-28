# How should the 1,018 iRules spec files be checked, and what counts as evidence?

- **Status:** answered (owner decision recorded in the plan)
- **Asked by:** `docs/work/name-handling/plan.md` Q6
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
| 2026-11-23 | 21.1.0.1 build 0.0.26 | see documents | Answered in the plan | [Audit method](../../../docs/work/name-handling/evidence/bigip-language-and-release.md#q6-audit-of-the-1018-irules-specs) |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q6:

```markdown
- **Q6. iRules command definitions.** How should the 1,018 iRules spec files be checked: arity, subcommands, per-event availability, per-version availability, `disabled_in_irules` Tcl commands, deprecated commands, and return types? What counts as evidence when no runtime is available here?

  **Answered.** Audit by version, invocation form, module/profile and event, then check representative return values and effects in TMM. Record disabled, deprecated, removed and unmeasured distinctly. On 21.1, `exec` and `open` were disabled, `matchclass` still ran, and two apparent `HTTP::header` arity errors wrote headers. Follow-up probes measured exact selector spelling and three-operand `matchclass` arity. Use offline checker observations, versioned F5 manuals and pinned appliance transcripts. Keep vendor files and raw tables outside the project. [Audit method](evidence/bigip-language-and-release.md#q6-audit-of-the-1018-irules-specs) · [Compiler cases](../../../evidence/bigip/tmsh-21.1-name-handling.md#rule-compiler) · [Runtime cases](../../../evidence/tcl/bigip-name-handling-tls-http.md)
```


## What the answers mean

The plan's answer stands; this file only gives it a stable home.

## Still open

Nothing for this directory.

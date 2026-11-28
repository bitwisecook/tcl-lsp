# Which BIG-IP and iRules fixes belong in the current LSP release?

- **Status:** answered (owner decision recorded in the plan)
- **Asked by:** `docs/work/name-handling/plan.md` Q10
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
| 2026-11-23 | 21.1.0.1 build 0.0.26 | see documents | Answered in the plan | [Release scope and acceptance](../../../docs/work/name-handling/evidence/bigip-language-and-release.md#q10-release-scope) |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q10:

```markdown
- **Q10. Scope against the release.** Which BIG-IP and iRules fixes belong in the current LSP release (wrong answers such as the orphan-monitor false positive and the SSL event order), and which wait for the data crate and generators?

  **Answered.** Ship the bounded wrong-answer fixes from item 107 with focused regressions for compound monitors, SSL order and side-specific profiles. Include individual name or command fixes when their regressions establish the change. Keep the full owner migration, data crate, generators and catalogue audit in items 111, 118 and 119 and the definition audit. [Release scope and acceptance](evidence/bigip-language-and-release.md#q10-release-scope)

Focused compiler, registry, SpecTcl loader, Studio web and VS Code checks
passed for the header forms, event order and TLS attachments. The MCP
scaffold suite passed all 25 tests. The BIG-IP data schema, editor
catalogue, iRule-test data and Tcl execution evidence checks passed. The
address fixtures, Rust report and query checks, and iControl codec
regressions also passed.

The eight failures in the earlier full registry run reproduced on
`6dc49c2452`. A full `rust-check` run stopped at a pre-existing Clippy
error in `tcl-codegen/src/codegen/native_compiler_pass.rs`. The `prep-pr`
run hit the local Make wrapper during the VS Code typecheck and an
outdated dependency build during smoke compilation. A direct GNU Make
rerun passed the VS Code typecheck and bundling, and a fresh focused
build passed the REST and capture regressions. The direct iRule host binding and SpecTcl round-trip tests passed. The full
live-session test stopped during bootstrap at the existing logical source
file provider assertion, before it could invoke the binding. The full
smoke gate and advisory equivalence-pack drift remain open. The work branch's AGENTS.md
exception permits incremental development pushes.


Before the final PR, move useful contracts and real experiments/tests into durable locations. Correct documentation/comments across the entire tracked repository, including generated guidance and files outside the implementation diff. Remove obsolete guidance, completed TODOs, development narratives, temporary ledgers/prompts/archives and their references, including this directory and the work-specific AGENTS exception. Preserve reproducible evidence and legal attribution. Complete all gates before creating a ready-to-merge PR; do not merge. This final cleanup is still required and is not completed by source-audit closure.
```


## What the answers mean

The plan's answer stands; this file only gives it a stable home.

## Still open

Nothing for this directory.

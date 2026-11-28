# Which source is authoritative for event order, event-to-profile requirements and per-event command availability?

- **Status:** answered (owner decision recorded in the plan)
- **Asked by:** `docs/work/name-handling/plan.md` Q5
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
| 2026-11-23 | 21.1.0.1 build 0.0.26 | see documents | Answered in the plan | [Event and profile decisions](../../../docs/work/name-handling/evidence/bigip-language-and-release.md#q5-events-and-profiles) · [Attachment cases](../tmsh-21.1-name-handling.md#ssl-rule-attachment) |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q5:

```markdown
- **Q5. Event and profile facts.** Which source is authoritative for event order, event-to-profile requirements and per-event command availability? Known disagreements to resolve: `f5-cli explain_flow` orders `CLIENTSSL_HANDSHAKE` before `CLIENTSSL_CLIENTHELLO`; MCP `irule_gen` gives SERVERSSL events a CLIENTSSL profile; the report generator, VS Code skeleton and `f5-xc` keep their own tables.

  **Answered.** Live TLS placed `CLIENTSSL_CLIENTHELLO` before `CLIENTSSL_HANDSHAKE`. The backend placed `SERVERSSL_CLIENTHELLO_SEND` and `SERVERSSL_SERVERHELLO` before `SERVERSSL_HANDSHAKE`. TMSH rejected CLIENTSSL alone for server handshake and accepted SERVERSSL or either tested persistence profile for attachment. Client handshake and server ClientHello send each require their own SSL profile. Use the registry for shared facts, with separate attachment, runtime and command/event results. [Event and profile decisions](evidence/bigip-language-and-release.md#q5-events-and-profiles) · [Attachment cases](../../../evidence/bigip/tmsh-21.1-name-handling.md#ssl-rule-attachment) · [Ordered TLS trace](../../../evidence/tcl/bigip-name-handling-tls-http.md)
```


## What the answers mean

The plan's answer stands; this file only gives it a stable home.

## Still open

Nothing for this directory.

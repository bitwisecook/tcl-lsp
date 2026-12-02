# Which source is authoritative for event order, event-to-profile requirements and per-event command availability?

- **Status:** answered (owner decision recorded in the plan)
- **Asked by:** `docs/work/name-handling/plan.md` Q5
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
| 2026-11-23 | 21.1.0.1 build 0.0.26 | see documents | Answered in the plan | [Event and profile decisions](../../../docs/work/name-handling/evidence/bigip-language-and-release.md#q5-events-and-profiles) · [Attachment cases](../tmsh-21.1-name-handling.md#ssl-rule-attachment) |
| 2026-12-02 | 21.1.0.1 build 0.0.26 | attach, TMM traffic, rule loader | Attach verdicts for 162 events × 48 stacks match the checker's attach column exactly; 58 events fired, with measured order, side and per-connection/per-request class; 20 disagreements with the registry's order model and 81 events whose registry `implied_profiles` differ from the attach requirement; registry vs loader command/event validity disagrees on 27,381 of 147,098 cells (18,449 registry-legal cells the loader refuses). | [event order](../irule-event-order-21.1.md) · [event/profile graph](../irule-event-profile-graph-21.1.md) · [command/event validity](../irule-command-event-validity-21.1.md) |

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

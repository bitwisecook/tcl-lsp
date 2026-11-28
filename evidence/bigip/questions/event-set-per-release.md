# Which of the registry's 176 event names does each release's rule loader accept?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q14
- **Waiting on it:** `rust/tcl-registry/src/events/event_props_table.rs`; 360 section 8
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

The registry lists 176 events; which ones a release knows decides availability diagnostics.

## What is needed

`when E { }` for every registry name, loader verdict only.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | rule loader (`verify`) | 163 accepted; 13 refused as `unknown event`: HTTP_CLASS_FAILED, HTTP_CLASS_SELECTED, IP_GTM, SIP_REQUEST_DONE, SIP_RESPONSE_DONE, TCP_GTM, UDP_GTM and six XML_* events. | [irule-event-set-21.1](../irule-event-set-21.1.md) |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q14:

```markdown
- **Q14. The event set per release.** Compile `when E {}` for all 176 registry event names on each pinned release. **Open**, for a lab probe ([360](../../design/registry/model/360-spectcl-f5-integration.md)).
```


## What the answers mean

The 13 names are not events on 21.1 (removed, renamed or module-specific). Acceptance says nothing about whether an event can fire on a given virtual server.

## Still open

17.1.x and 17.5.x.

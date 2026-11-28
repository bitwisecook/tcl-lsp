# Is a command whose profile the virtual server lacks refused at attach, at load, or at run time?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q35; `docs/work/name-handling/bigip-name-checks.md` section 6 item 41
- **Waiting on it:** `irule-hud` (configuration error or silent handler)
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

See the source item named in **Asked by**; its text is the full question.

## What is needed

The observations the source item lists, in TMM unless it names another context.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | attach | Attaching an `HTTP_REQUEST` rule to a `tcp`-only virtual server is refused: `01071912:3: HTTP_REQUEST event in rule (…) requires an associated HTTP or FASTHTTP profile`. A proc using `HTTP::path` called from `CLIENT_ACCEPTED` is refused the same way (`HTTP::path in rule … requires an associated HTTP or ICAP profile`). | [hud-http-rule-on-tcp-only-virtual](../../tcl/bigip-bq-hud-http-rule-on-tcp-only-virtual.md) · [xc-proc-getter-no-http-profile](../../tcl/bigip-bq-xc-proc-getter-no-http-profile.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | rule loader | `HTTP::uri` literally in `CLIENT_ACCEPTED` is a load error (`command is not valid in current event context`). | [hud-command-outside-event-client-accepted](../../tcl/bigip-bq-hud-command-outside-event-client-accepted.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | attach | The attach check follows `call` into procs: a proc that uses `HTTP::method` and is called from `RULE_INIT` makes the attach fail (`does not satisfy cmd/event/profile requirement`). | [xc-proc-getter-contexts](../../tcl/bigip-bq-xc-proc-getter-contexts.md) |

All evidence files for this question:

- [hud-command-outside-event-client-accepted](../../tcl/bigip-bq-hud-command-outside-event-client-accepted.md)
- [hud-http-rule-on-tcp-only-virtual](../../tcl/bigip-bq-hud-http-rule-on-tcp-only-virtual.md)
- [xc-proc-getter-contexts](../../tcl/bigip-bq-xc-proc-getter-contexts.md)
- [xc-proc-getter-no-http-profile](../../tcl/bigip-bq-xc-proc-getter-no-http-profile.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q35:

```markdown
- **Q35. A command whose profile the virtual server lacks.** Is the attach refused, or does the handler load and never fire; is a command outside its event a load or run-time error? **Open**, for a lab probe; procedure: bigip-name-checks item 41.
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 41:

```markdown
41. **A command whose profile the virtual server lacks.** (a) Attach `when HTTP_REQUEST { log local0. "BNC41|[HTTP::uri]" }` to a second virtual server with only the `tcp` profile; record whether `tmsh` refuses the attach and its full message. (b) Load `when CLIENT_ACCEPTED { log local0. "BNC41|[HTTP::uri]" }` on `/Common/bnc_vs`; record ACCEPT or the message, and if accepted what one connection logs. Decides whether `irule-hud` reports a missing HUD filter as a configuration error (refused attach) or a handler that never fires, and whether a command used outside its event is a load or run-time error.
```


## What the answers mean

Missing profiles are configuration errors at attach; out-of-event literals are load errors; both checks see through `call`.

## Still open

Other releases.

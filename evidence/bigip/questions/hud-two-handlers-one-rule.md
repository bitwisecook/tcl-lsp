# Does the loader accept two handlers for one event at one priority in one rule?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q32; `docs/work/name-handling/bigip-name-checks.md` section 6 item 35
- **Waiting on it:** `irule-hud` (load error or source order)
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

See the source item named in **Asked by**; its text is the full question.

## What is needed

The observations the source item lists, in TMM unless it names another context.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | rule loader | Refused: `["Duplicate event"]`, at the default priority and at 600. | [hud-two-handlers-one-rule-default](../../tcl/bigip-bq-hud-two-handlers-one-rule-default.md) · [hud-two-handlers-one-rule-p600](../../tcl/bigip-bq-hud-two-handlers-one-rule-p600.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | rule loader + TMM traffic | Different priorities for one event in one rule load and run in priority order (100 before 200, whatever the source order). A default-priority handler beside `priority 500` is a `Duplicate event`: the default priority is 500. | [hud-two-handlers-one-rule-different-priorities](../../tcl/bigip-bq-hud-two-handlers-one-rule-different-priorities.md) · [hud-two-handlers-one-rule-default-and-explicit](../../tcl/bigip-bq-hud-two-handlers-one-rule-default-and-explicit.md) |

All evidence files for this question:

- [hud-two-handlers-one-rule-default](../../tcl/bigip-bq-hud-two-handlers-one-rule-default.md)
- [hud-two-handlers-one-rule-default-and-explicit](../../tcl/bigip-bq-hud-two-handlers-one-rule-default-and-explicit.md)
- [hud-two-handlers-one-rule-different-priorities](../../tcl/bigip-bq-hud-two-handlers-one-rule-different-priorities.md)
- [hud-two-handlers-one-rule-p600](../../tcl/bigip-bq-hud-two-handlers-one-rule-p600.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q32:

```markdown
- **Q32. Two handlers for one event at one priority in one rule.** Does the loader accept them, and in what order do they run? **Open**, for a lab probe; procedure: bigip-name-checks item 35.
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 35:

```markdown
35. **Two handlers for one event at one priority in one rule.** Load `bnc_ra` as `when HTTP_REQUEST { log local0. "BNC35|1" }` followed by `when HTTP_REQUEST { log local0. "BNC35|2" }`, and again with `priority 600` on both. Record ACCEPT or the loader's full message; if accepted, send one request and record the order of `1` and `2`. Decides whether `irule-hud` reports such a pair as a load error or orders it by source position.
```


## What the answers mean

Report a same-priority pair as a load error, counting the default as 500; order different priorities by priority.

## Still open

Nothing for 21.x.

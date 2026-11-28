# What do `return` and `HTTP::respond` leave running?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q33; `docs/work/name-handling/bigip-name-checks.md` section 6 items 37 and 38 (a)
- **Waiting on it:** iRules prompt; `tcl-irule-test`; `irules_checks::tests::irule1201_http_after_respond_fires`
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `return` ends only its handler: a later handler in the same rule and in another rule run, and the request is balanced. | [hud-return-ends-handler](../../tcl/bigip-bq-hud-return-ends-handler.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | After `HTTP::respond`, a later rule's handler runs with `HTTP::has_responded` 1; its own `HTTP::respond` fails with `Operation not supported. Multiple redirect/respond invocations not allowed`; the client gets the first response. | [hud-respond-then-later-rule](../../tcl/bigip-bq-hud-respond-then-later-rule.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `HTTP::respond` then `pool` in the same handler: 200 `ok`, the `pool` has no effect and the handler continues (TS-03). | [ts03-request-lifecycle](../../tcl/bigip-bq-ts03-request-lifecycle.md) |

All evidence files for this question:

- [hud-respond-then-later-rule](../../tcl/bigip-bq-hud-respond-then-later-rule.md)
- [hud-return-ends-handler](../../tcl/bigip-bq-hud-return-ends-handler.md)
- [ts03-request-lifecycle](../../tcl/bigip-bq-ts03-request-lifecycle.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q33:

```markdown
- **Q33. What `return` and a response leave running.** Does `return` end only its handler, do later handlers in other rules run after `HTTP::respond`, what does `HTTP::has_responded` report there, and what does a second respond do? **Open**, for a lab probe; procedure: bigip-name-checks items 37 and 38 (a).
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 37:

```markdown
37. **What `return` ends.** `bnc_ra`: `when HTTP_REQUEST priority 100 { log local0. "BNC37|a1"; return; log local0. "BNC37|a2" }` and `when HTTP_REQUEST priority 200 { log local0. "BNC37|a3" }`; `bnc_rb`: `when HTTP_REQUEST priority 300 { log local0. "BNC37|b" }`. Send one request. Confirms the prompt if the lines are `a1`, `a3`, `b` and the request is load balanced normally.
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 38:

```markdown
38. **A response followed by later handlers.** (a) `bnc_ra`: `when HTTP_REQUEST priority 100 { HTTP::respond 200 content a }`; `bnc_rb`: `when HTTP_REQUEST priority 300 { log local0. "BNC38|b|[HTTP::has_responded]"; HTTP::respond 200 content b }`. (b) The same with `event disable all; return` after the `HTTP::respond` in `bnc_ra`. For each, send one request and record: whether the `b` line appears and its `has_responded` value, any Tcl error in `/var/log/ltm` (full text), the body and status the client receives, and whether the connection is reset. Confirms the prompt if in (a) `b` runs with `1` and the second respond is an error; (b) shows whether `event disable all` in one iRule stops another iRule's handler.
```


## What the answers mean

The answers speak for themselves; no interpretation beyond them.

## Still open

Other releases.

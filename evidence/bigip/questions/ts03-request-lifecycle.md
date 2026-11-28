# TS-03: `reject`, respond-then-pool, plain pool

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 21
- **Waiting on it:** `live_session_drives_the_request_lifecycle`, `embedded_session_scenarios`, `harness_runs_the_tmm_84_surface`, `tmm_select_mode_survives_the_per_test_reset`; `f5-cli` `explain_flow::simulate_*`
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `/r` reset (`iRule execution (reject command)`); `/h` 200 `ok` and the `pool` after it has no effect; `/x` balanced to the pool. | [ts03-request-lifecycle](../../tcl/bigip-bq-ts03-request-lifecycle.md) |

All evidence files for this question:

- [ts03-request-lifecycle](../../tcl/bigip-bq-ts03-request-lifecycle.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 21:

```markdown
21. **TS-03, request lifecycle.** Tests: `live_session_drives_the_request_lifecycle`, `embedded_session_scenarios`, `harness_runs_the_tmm_84_surface`, `tmm_select_mode_survives_the_per_test_reset`; `f5-cli` `explain_flow::simulate_*`. Rule: `when HTTP_REQUEST { if {[HTTP::uri] eq "/r"} { reject } elseif {[HTTP::uri] eq "/h"} { HTTP::respond 200 content ok; pool never_used } else { pool api_pool } }`. Request `/r`, `/h` and `/x`. Confirms: `/r` resets the connection, `/h` answers 200 `ok` and the `pool` after it has no effect, `/x` is balanced to `api_pool`.
```


## What the answers mean

The answers speak for themselves; no interpretation beyond them.

## Still open

Other releases.

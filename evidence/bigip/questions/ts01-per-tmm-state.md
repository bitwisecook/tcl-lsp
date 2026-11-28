# TS-01: per-TMM state, `after`, and a rule re-save

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 19
- **Waiting on it:** `tcl-irule-test` `live::tests::worker_*` and the others listed in item 19; `irules::irule6001_*`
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `RULE_INIT` once per TMM; each TMM's `static::n` counts on its own; `after 100` runs in the TMM that scheduled it; re-saving the rule logs `init` on every TMM and `n` restarts at 1. With the check's `set ::g` the rule is demoted to one TMM and `after` lines never appear for connections closed within 100 ms. | [ts01b-per-tmm-state-cmp](../../tcl/bigip-bq-ts01b-per-tmm-state-cmp.md) · [ts01-per-tmm-state](../../tcl/bigip-bq-ts01-per-tmm-state.md) |

All evidence files for this question:

- [ts01-per-tmm-state](../../tcl/bigip-bq-ts01-per-tmm-state.md)
- [ts01b-per-tmm-state-cmp](../../tcl/bigip-bq-ts01b-per-tmm-state-cmp.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 19:

````markdown
19. **TS-01, per-TMM state.** Tests: `tcl-irule-test` `live::tests::{worker_*, rule_init_uses_each_workers_global_cells_once, rule_creation_and_recreation_initialise_only_the_owned_rule_on_four_workers, scheduled_callback*, event_errors_preserve_cells_and_restore_worker_rule_activation, event_frames_preserve_cells_aliases_and_traces, retained_event_frame_preserves_native_completion_options, measured_rule_lookup_uses_partition_root_and_keeps_activated_callables, named_rules_keep_procedures_owned_and_route_call_without_extra_frames, measured_event_names_enter_the_actual_connection_frame_and_restore_policy}`; server `irules::irule6001_*`. On a BIG-IP with at least two TMMs (`tmsh show sys tmm-info`), attach to a virtual server:
    ```tcl
    when RULE_INIT { set static::n 1; log local0. "init tmm=[TMM::cmp_unit] n=$static::n" }
    when CLIENT_ACCEPTED { incr static::n; set ::g $static::n; log local0. "conn tmm=[TMM::cmp_unit] n=$static::n g=$::g"
        after 100 { log local0. "later tmm=[TMM::cmp_unit] n=$static::n" } }
    ```
    Open six connections spread over the TMMs, then re-save the rule and open six more. Confirms the tests: `init` appears once per TMM; each TMM's `n` counts on its own and is never shared; the `later` line runs in the TMM that scheduled it; after the rule is re-saved every TMM logs `init` again and `n` starts from 1.
````


## What the answers mean

The tests' model holds.

## Still open

Other releases.

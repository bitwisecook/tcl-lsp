# TS-06: `priority`/`timing` modifiers, computed heads, snatpool members

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 24
- **Waiting on it:** `itest_loader_event_registration_matches_rust_when_blocks`, `measured_loader_checks_original_source_and_keeps_dynamic_runtime_commands`, `scf_loader_stores_parsed_snatpool_members`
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | tmsh | An `ltm snatpool` block with two members loads and stores both; one `ltm snat-translation` per member is created. | [snatpool-scf-21.1](../snatpool-scf-21.1.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | `when HTTP_REQUEST priority 100 timing off` registers only `HTTP_REQUEST` (and `CLIENT_ACCEPTED`); a computed unknown head loads and fails at run time with `invalid command name`. | [ts06-loader-modifiers-and-computed-head](../../tcl/bigip-bq-ts06-loader-modifiers-and-computed-head.md) |

All evidence files for this question:

- [ts06-loader-modifiers-and-computed-head](../../tcl/bigip-bq-ts06-loader-modifiers-and-computed-head.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 24:

```markdown
24. **TS-06, loader.** Tests: `itest_loader_event_registration_matches_rust_when_blocks`, `measured_loader_checks_original_source_and_keeps_dynamic_runtime_commands`, `scf_loader_stores_parsed_snatpool_members`. Load a rule with `when HTTP_REQUEST priority 100 timing off { ... }` and one with `when CLIENT_ACCEPTED { ... }` plus a computed command head; load an SCF with a `ltm snatpool` block. Confirms: `priority` and `timing` are loader modifiers (not events), the registered events are exactly the `when` events, a computed head is accepted and fails at run time, the snatpool members are stored.
```


## What the answers mean

The answers speak for themselves; no interpretation beyond them.

## Still open

Nothing for 21.x.

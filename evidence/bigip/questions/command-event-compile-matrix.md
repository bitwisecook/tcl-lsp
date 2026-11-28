# For each release, which commands (per invocation form) does the loader accept in which events, and which only with a warning?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q15
- **Waiting on it:** 360 section 8 (the 120 pairs); per-event availability in the registry
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Per-form availability comes from unmeasured tables; 360 section 8 measured only 120 pairs.

## What is needed

The command × event matrix from the per-form facts, warnings recorded separately, per release.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | rule loader | Every multi-word subcommand form in the registry (309) in every event the loader accepts (163), where the bare command is valid: 24,725 cells, 23,387 valid, 795 invalid, 543 invalid with a warning; spot-checked one form per rule. | [irule-subcommand-event-matrix-21.1](../irule-subcommand-event-matrix-21.1.md) · [`results/21.1-subcommand-event-matrix.json`](../../../scripts/dev/bigip-probes/results/21.1-subcommand-event-matrix.json) |
| 2026-11-20 | 21.1.0.1 build 0.0.26 | rule loader | Every documented bare command in every documented event (`scripts/dev/bigip-probes/results/21.1-event-matrix.json`, method `open-questions/evmatrix.py`); invalid and invalid-warn cells recorded. | [`results/21.1-event-matrix.json`](../../../scripts/dev/bigip-probes/results/21.1-event-matrix.json) |

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q15:

```markdown
- **Q15. The command × event compile matrix per release.** Generate the matrix from the facts per form, extending 360 §8's 120 pairs. Record warnings separately. **Open**, for a lab probe ([360](../../design/registry/model/360-spectcl-f5-integration.md)).
```


## What the answers mean

The loader does check context per subcommand: 149 subcommand forms are refused (795 cells) or warned (543) in events where their bare command is valid, for example `event info` outside a handful of events, `ACCESS::saml authn` in the SAML SLO events, `SIP::header value` outside the SIP events. The registry's per-event availability must be per subcommand form, not per command. Argument-dependent forms (getter and setter of the same subcommand) showed no difference in the checks made.

## Still open

Nothing for 21.x. Argument-dependent selection was sampled (getter and setter of `HTTP::uri`, `HTTP::header remove` with and without its argument, `HTTP::respond` with and without a status) and never changed the event verdict; it was not swept.

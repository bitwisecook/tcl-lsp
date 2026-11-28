# Which Tcl 8.4 is the baseline where 8.4.6, 8.4.13 and 8.4.20 disagree?

- **Status:** answered (owner decision 2026-11-28)
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 1
- **Waiting on it:** the 8.4 vectors (pinned on 8.4.20); BIGIP-NAME-024
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The vectors use 8.4.20, the on-box control is 8.4.13, the embedded Tcl is 8.4.6.

## What is needed

A decision: should "matches 8.4" mean 8.4.6 where patch levels differ?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | n/a | n/a | Owner: for F5 profiles, measured F5 wins. Every claim about an F5 context cites an appliance measurement; stock 8.4.x (the vectors on 8.4.20, the on-box 8.4.13) is a control only. Without a measurement the behaviour is unknown, not assumed to be 8.4. | this file |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | all | Embedded Tcl measured as 8.4.6 in TMM, `cli script`, iApp and iCall; on-box `tclsh8.4` is 8.4.13. | [identity-tmm](../../tcl/bigip-bq-identity-tmm.md) · [identity-tclsh84](../../tcl/bigip-bq-identity-tclsh84.md) |

All evidence files for this question:

- [identity-tclsh84](../../tcl/bigip-bq-identity-tclsh84.md)
- [identity-tmm](../../tcl/bigip-bq-identity-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 1:

```markdown
1. **Which 8.4 is the baseline?** The vectors are pinned on 8.4.20, the
   on-box control is 8.4.13 and the embedded Tcl is 8.4.6. Re-importing an
   already imported command (BIGIP-NAME-024) may be one place where they
   differ. Should "matches 8.4" mean 8.4.6 where the patch levels disagree?
```


## What the answers mean

Owner note (2026-11-28): F5's Tcl was split off from Tcl 8.4.6 and has been heavily customised since. The measurements agree: all F5 contexts report 8.4.6, yet differ from stock 8.4 in shift masking ([expr-wide-shift](expr-wide-shift.md)), negative `format %c` ([format-c-negative](format-c-negative.md)), word operators in every host ([expr-word-operators](expr-word-operators.md)), `info vartype`, word size per host ([scriptd-interpreter-identity](scriptd-interpreter-identity.md)) and load-time checking. So 8.4.6 is the branch point, but F5 behaviour should be cited from a measurement rather than inferred from any stock 8.4 patch level.

## Still open

Nothing.

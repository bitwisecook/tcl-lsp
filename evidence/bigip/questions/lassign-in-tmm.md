# Does TMM have `lassign`?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 32
- **Waiting on it:** `tcl-irule-test` `live::tests::harness_runs_the_tmm_84_surface`; `native_list_assignment.rs`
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | No: a literal `lassign` is refused at load (`undefined procedure: lassign`); at run time `invalid command name "lassign"`, `info commands lassign` is empty. Also absent in cli, iApp, iCall. | [lassign-availability](../../tcl/bigip-bq-lassign-availability.md) · [lassign-literal-load](../../tcl/bigip-bq-lassign-literal-load.md) |

All evidence files for this question:

- [lassign-availability](../../tcl/bigip-bq-lassign-availability.md)
- [lassign-literal-load](../../tcl/bigip-bq-lassign-literal-load.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 32:

```markdown
32. **`lassign` in TMM** (simulator refusal, test scrub). `tcl-irule-test` `live::tests::harness_runs_the_tmm_84_surface` runs `lassign` and the Rust VM refuses it under `f5-irules` because no list-assignment invocation grammar is selected for an F5 profile (`tcl-registry` `native_list_assignment.rs`, `list_assignment_invocation`: Tcl 8.5, 8.6, 9.x and Jim only). Not on record for 21.1.0.1. In `when HTTP_REQUEST`, log the result of each, each in its own rule load:
    - `log local0. [catch {lassign {a b c} x y} r] ; log local0. "r=$r x=$x y=$y"`
    - `log local0. [catch {lassign {a b}} r]` and `log local0. $r` (arity: tclsh 8.5 and later require a target variable list, 8.4 has no `lassign`)
    - `log local0. [catch {lassign {a b c} x y z w} r]` and `log local0. $r`
    - `log local0. [info commands lassign]`
    Confirms the test and lets `list_assignment_invocation` take an F5 row: `lassign` exists with the Tcl 8.5 grammar and its extra elements are returned (`b c` for the first line), or it is absent (`invalid command name "lassign"`), in which case the test's use of `lassign` is the claim that fails.
```


## What the answers mean

`harness_runs_the_tmm_84_surface`'s use of `lassign` is the claim that fails; no F5 row for `list_assignment_invocation`.

## Still open

17.1.x, 17.5.x.

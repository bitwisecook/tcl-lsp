# BIGIP-NAME-074: In TMM, is the first word of `switch $mode {…}` read as an option when `$mode` begins with `-`, as tclsh 8.4 reads it, or always as the subject, as 8.5 and later read a two-word `switch`?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-074
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Under the 8.4 reading the clause list has no single layout, so the analysis does not lower its arms and cannot see a `set debug 1` inside them. IRULE5001 then treats the debug-flag index as open and stays quiet (ruling recorded in the test-scrub README). The test `analyser::irules_event_checks::tests::irule5001_quiet_for_flag_set_in_a_switch_arm_of_a_setup_event` depends on it. Not measured.

## What is needed

In TMM, is the first word of `switch $mode {…}` read as an option when `$mode` begins with `-`, as tclsh 8.4 reads it, or always as the subject, as 8.5 and later read a two-word `switch`?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | Loader results per rule: [[0, 0]]. Lines: BNC\|BIGIP-NAME-074\|dash\|1\|bad option "-glob {set r arm} default {set r dflt}": must be -exact, -glob, -regexp, or --; BNC\|BIGIP-NAME-074\|plain\|arm | [check-074-tmm](../../tcl/bigip-bq-check-074-tmm.md) |

All evidence files for this question:

- [check-074-tmm](../../tcl/bigip-bq-check-074-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-074:

````markdown
#### BIGIP-NAME-074 — A `switch` subject that begins with `-` and no `--`

- **Question.** In TMM, is the first word of `switch $mode {…}` read as an option when `$mode` begins with `-`, as tclsh 8.4 reads it, or always as the subject, as 8.5 and later read a two-word `switch`?
- **Why the toolchain needs it.** Under the 8.4 reading the clause list has no single layout, so the analysis does not lower its arms and cannot see a `set debug 1` inside them. IRULE5001 then treats the debug-flag index as open and stays quiet (ruling recorded in the test-scrub README). The test `analyser::irules_event_checks::tests::irule5001_quiet_for_flag_set_in_a_switch_arm_of_a_setup_event` depends on it. Not measured.
- **Environments.** TMM `CLIENT_ACCEPTED`.

```tcl
when CLIENT_ACCEPTED {
    set mode -glob
    log local0. "BNC|BIGIP-NAME-074|dash|[catch {switch $mode {-glob {set r arm} default {set r dflt}}} m]|$m"
    set mode loud
    log local0. "BNC|BIGIP-NAME-074|plain|[switch $mode {loud {set r arm} default {set r dflt}}]"
}
```

| Label | Tcl 8.4 | Basis |
| --- | --- | --- |
| `dash` | `1` and `bad option "-glob {set r arm} default {set r dflt}": must be -exact, -glob, -regexp, or --` | tclsh 8.4.20 |
| `dash` | `0` and `arm` | tclsh 8.5.19, 8.6.18, 9.0.4, 9.1.0 (for contrast) |
| `plain` | `arm` | tclsh 8.4.20 to 9.1.0 |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |

### 4.8 tmsh, iApp and iCall

The tmsh-hosted contexts share an interpreter build but are entered differently; run each check in every context its environment line lists.
````


## What the answers mean

See the evidence lines; the check's own expectation table in the work order states what each outcome means.

## Still open

Nothing for 21.x.

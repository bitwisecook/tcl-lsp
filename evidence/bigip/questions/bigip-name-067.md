# BIGIP-NAME-067: Are tmsh object and field names opaque strings (hyphens, slashes) rather than Tcl names, and does the optional variable argument create a variable in the caller's frame?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-067
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The registry gives `tmsh::get_field_value <object> <field_name>` (`rust/tcl-registry/src/commands/iapps/tmsh__get_field_value.rs`) no variable-name role; a third, variable-name argument would need one.

## What is needed

Are tmsh object and field names opaque strings (hyphens, slashes) rather than Tcl names, and does the optional variable argument create a variable in the caller's frame?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Ran; no stock control for this area (work order section 2.5). Lines: `obj` 0\|{sys global-settings} {}; `field` 0\|bigip.bitwisecook.org; `missing` 1\|field not present: "bnq67-none"; `intovar` 0\|1 1 0; `clean` 0\| | [check-067-cli](../../tcl/bigip-bq-check-067-cli.md) · [check-067-iapp](../../tcl/bigip-bq-check-067-iapp.md) · [check-067-icall](../../tcl/bigip-bq-check-067-icall.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Ran; no stock control for this area (work order section 2.5). Lines: `obj` 0\|{sys global-settings} {}; `field` 0\|bigip.bitwisecook.org; `missing` 1\|field not present: "bnq67-none"; `intovar` 0\|1 1 1; `clean` 0\| | [check-067-cli](../../tcl/bigip-bq-check-067-cli.md) · [check-067-iapp](../../tcl/bigip-bq-check-067-iapp.md) · [check-067-icall](../../tcl/bigip-bq-check-067-icall.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Ran; no stock control for this area (work order section 2.5). Lines: `obj` 0\|{sys global-settings} {}; `field` 0\|bigip.bitwisecook.org; `missing` 1\|field not present: "bnq67-none"; `intovar` 0\|1 1 1; `clean` 0\| | [check-067-cli](../../tcl/bigip-bq-check-067-cli.md) · [check-067-iapp](../../tcl/bigip-bq-check-067-iapp.md) · [check-067-icall](../../tcl/bigip-bq-check-067-icall.md) |

All evidence files for this question:

- [check-067-cli](../../tcl/bigip-bq-check-067-cli.md)
- [check-067-iapp](../../tcl/bigip-bq-check-067-iapp.md)
- [check-067-icall](../../tcl/bigip-bq-check-067-icall.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-067:

````markdown
#### BIGIP-NAME-067 — tmsh object field names with `tmsh::get_field_value`

- **Question.** Are tmsh object and field names opaque strings (hyphens, slashes) rather than Tcl names, and does the optional variable argument create a variable in the caller's frame?
- **Why the toolchain needs it.** The registry gives `tmsh::get_field_value <object> <field_name>` (`rust/tcl-registry/src/commands/iapps/tmsh__get_field_value.rs`) no variable-name role; a third, variable-name argument would need one.
- **Environments.** tmsh cli script (shown); iApp implementation and iCall with the §2 wrappers, using `eval $bnc_s`.
- **Already on record.** Not measured.
- **Note.** `tmsh::get_config` is given `/sys global-settings hostname`; if this build wants another component spelling, change it and return the text that ran.

```tcl
cli script /Common/bnc_c67 {
proc script::run {} {
    set bnc_id BIGIP-NAME-067
    set bnc_obs {
        obj     {set o [lindex [tmsh::get_config /sys global-settings hostname] 0]; list [tmsh::get_type $o] [tmsh::get_name $o]}
        field   {set o [lindex [tmsh::get_config /sys global-settings hostname] 0]; tmsh::get_field_value $o hostname}
        missing {set o [lindex [tmsh::get_config /sys global-settings hostname] 0]; tmsh::get_field_value $o bnq67-none}
        intovar {set o [lindex [tmsh::get_config /sys global-settings hostname] 0]; set n [tmsh::get_field_value $o hostname bnq67v]; list $n [info exists bnq67v] [info exists ::bnq67v]}
        clean   {catch {unset bnq67v}; catch {unset o}; catch {unset n}; list}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        puts "BNC|$bnc_id|cli|$bnc_l|$bnc_rc|$bnc_r"
    }
}
}
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `obj` | `0`, to be recorded | n/a | n/a |
| `field` | `0`, the configured hostname | n/a | n/a |
| `missing` | `1`, to be recorded | n/a | n/a |
| `intovar` | `0`, to be recorded (three-argument form; record the error if it does not exist) | n/a | n/a |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

No stock control applies; the lines are the answer.

## Still open

Nothing for 21.x.

# F5 question: original-formal-name-source: on-box tclsh 8.5

## Question

`experiments/name-handling/f5/questions/original-formal-name-source.md`: what exact decoded parameter names does `info args` report for each quoted, defaulted or escaped formal-list form, and does a repeated definition affect only the current command?

Filed under [original-formal-name-source](../bigip/questions/original-formal-name-source.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.5` context. The script below was copied to the appliance and run.

The finite source is the probe the question file named, recovered from git history; it runs unchanged except that `puts [list ...]` became the context's emitter `bq_emit out [list ...]`.

## Script

```tcl-visible
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; puts "BQ|tclsh|$label|$value" }
proc p {first {"as" ""} {third value}} {return FIRST}
bq_emit out [list defaults_and_quoted [info args p]]
proc p "other {last default}" {return SECOND}
bq_emit out [list quoted_parent [info args p]]
proc p "first\x20second" {return VALUE}
bq_emit out [list escaped_parent [info args p]]
proc p {"as" value extra} {return 1}
bq_emit out [list quoted_marker [info args p]]

bq_emit done 1
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, on-box `tclsh8.5`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: process standard output
- Exit status: decoded below
- Standard output: decoded below
- Standard error: Not recorded
- Recorded result:

```text-visible
RUN rc=0
OUT BQ|tclsh|out|defaults_and_quoted {first as third}
OUT BQ|tclsh|out|quoted_parent {other last}
OUT BQ|tclsh|out|escaped_parent {first second}
OUT BQ|tclsh|out|quoted_marker {as value extra}
OUT BQ|tclsh|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

# F5 question: ssa-empty-read-write-names: `cli script`

## Question

`experiments/name-handling/f5/questions/ssa-empty-read-write-names.md`: can `set`/`incr` access the empty variable name (does the captured result equal 5); does `foreach` with a literal empty name bind the value read by `${}`; does `dict with` preserve the literal `{$name}` and the empty name; does `foreach` keep `{$name}` distinct from `name`? The SSA builder's handling of empty and literal-dollar names needs the F5 answer.

Filed under [ssa-empty-read-write-names](../bigip/questions/ssa-empty-read-write-names.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The finite source is the probe the question file named, recovered from git history; it runs unchanged except that `puts [list ...]` became the context's emitter `bq_emit out [list ...]`.

## Script

```tcl-visible
cli script /Common/bnc_cq {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; puts "BQ|cli|$label|$value" }
proc script::run {} {
proc run {label body} {
 set code [catch [list uplevel 1 $body] result]
 bq_emit out [list $label $code $result]
}
run empty_incr {set {} 4; incr {}; set {}}
run empty_foreach {foreach {{}} {VALUE} {set saved ${}}; set saved}
run dollar_dict_with {set {$name} {key VALUE}; dict with {$name} {set saved $key}; set saved}
run empty_dict_with {set {} {key VALUE}; dict with {} {set saved $key}; set saved}
run literal_dollar_foreach {foreach {{$name}} {VALUE} {set saved ${$name}}; set saved}

bq_emit done 1
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, tmsh `cli script`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `tmsh run cli script`, standard output
- Exit status: decoded below
- Standard output: decoded below
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=1 01070712:3: /Common/bnc_cq:2: error: [proc ::script::run redefines proc ::script::run on line 3][proc script::run {} {
proc run {label body} {
 set code [catch [list uplevel 1 $body] result]
 bq_emit out [list $label $code $result]
}
run empty_incr {set {} 4; incr {}; set {}}
run empty_foreach {foreach {{}} {VALUE} {set saved ${}}; set saved}
run dollar_dict_with {set {$name} {key VALUE}; dict with {$name} {set saved $key}; set saved}
run empty_dict_with {set {} {key VALUE}; dict with {} {set saved $key}; set saved}
run literal_dollar_foreach {foreach {{$name}} {VALUE} {set saved ${$name}}; set saved}

bq_emit done 1
}]
/Common/bnc_cq:7: error: [Procs must have names][run empty_incr {set {} 4; incr {}; set {}}]
/Common/bnc_cq:8: error: [Procs must have names][run empty_foreach {foreach {{}} {VALUE} {set saved ${}}; set saved}]
/Common/bnc_cq:9: error: [Procs must have names][run dollar_dict_with {set {$name} {key VALUE}; dict with {$name} {set saved $key}; set saved}]
/Common/bnc_cq:10: error: [Procs must have names][run empty_dict_with {set {} {key VALUE}; dict with {} {set saved $key}; set saved}]
/Common/bnc_cq:11: error: [Procs must have names][run literal_dollar_foreach {foreach {{$name}} {VALUE} {set saved ${$name}}; set saved}]
/Common/bnc_cq:13: error: [Procs must have names][bq_emit done 1]


Unexpected Error: Loading configuration process failed.
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

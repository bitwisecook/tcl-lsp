# F5 question: ssa-empty-read-write-names: iApp implementation

## Question

`experiments/name-handling/f5/questions/ssa-empty-read-write-names.md`: can `set`/`incr` access the empty variable name (does the captured result equal 5); does `foreach` with a literal empty name bind the value read by `${}`; does `dict with` preserve the literal `{$name}` and the empty name; does `foreach` keep `{$name}` distinct from `name`? The SSA builder's handling of empty and literal-dollar names needs the F5 answer.

Filed under [ssa-empty-read-write-names](../bigip/questions/ssa-empty-read-write-names.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The finite source is the probe the question file named, recovered from git history; it runs unchanged except that `puts [list ...]` became the context's emitter `bq_emit out [list ...]`.

## Script

```tcl-visible
sys application template /Common/bnc_aq {
  actions { definition {
    implementation {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_c787e981.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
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
    presentation {

    }
  } }
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, iApp implementation

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `execute-action definition`, lines the implementation appended to a file under `/var/tmp`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
CREATE rc=0 $ tmsh -q create sys application service bnc_aq_svc template /Common/bnc_aq⟦SPACE⟧
LOG(create) BQ|iapp|out|empty_incr 0 5
LOG(create) BQ|iapp|out|empty_foreach 0 VALUE
LOG(create) BQ|iapp|out|dollar_dict_with 1 {invalid command name "dict"}
LOG(create) BQ|iapp|out|empty_dict_with 1 {invalid command name "dict"}
LOG(create) BQ|iapp|out|literal_dollar_foreach 0 VALUE
LOG(create) BQ|iapp|done|1
RUN rc=0
LOG BQ|iapp|out|empty_incr 0 5
LOG BQ|iapp|out|empty_foreach 0 VALUE
LOG BQ|iapp|out|dollar_dict_with 1 {invalid command name "dict"}
LOG BQ|iapp|out|empty_dict_with 1 {invalid command name "dict"}
LOG BQ|iapp|out|literal_dollar_foreach 0 VALUE
LOG BQ|iapp|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

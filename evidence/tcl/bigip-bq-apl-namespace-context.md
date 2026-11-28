# APL publication, Namespace context: namespace-context

## Question

`experiments/name-handling/apl-source-variable-geometry/f5-questions.md`, row Namespace context: how does an APL presentation field become a Tcl variable in the iApp implementation? The LSP's APL model assumes a `section__field` global; nothing on record measured the operand forms, collisions, punctuation, repetition, namespace context or source roles.

Filed under [apl-variable-geometry](../bigip/questions/apl-variable-geometry.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The template (presentation and implementation) was merged; the service was then created with the `CREATE` command shown, which runs the implementation once (`LOG(create)` lines). A refused template means no service was created.

## Script

```tcl-visible
sys application template /Common/bnc_aq {
  actions { definition {
    implementation {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_7f0565b8.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
set bq_obs {
    proc-plain {proc ::bnq_apl_p {} { return [list [catch {set basic__addr} r] $r] }; ::bnq_apl_p}
    proc-global {proc ::bnq_apl_q {} { return $::basic__addr }; ::bnq_apl_q}
    proc-global-decl {proc ::bnq_apl_r {} { global basic__addr; return $basic__addr }; ::bnq_apl_r}
    namespace-eval-plain {namespace eval ::bnq_apl_ns { list [catch {set basic__addr} r] $r [namespace current] }}
    namespace-eval-variable {namespace eval ::bnq_apl_ns { list [info exists ::bnq_apl_ns::basic__addr] [catch {variable basic__addr; set basic__addr} r] $r }}
    upvar-0 {upvar #0 basic__addr link; set link}
    trace-is-variable {list [trace vinfo ::basic__addr] [array exists ::basic__addr]}
}
foreach {bq_l bq_s} $bq_obs {
    set bq_c [catch {eval $bq_s} bq_r]
    if {[string length $bq_r] <= 700} { bq_emit $bq_l "$bq_c|$bq_r"; continue }
    for {set bq_i 0} {$bq_i * 700 < [string length $bq_r]} {incr bq_i} {
        bq_emit "$bq_l#$bq_i" "$bq_c|[string range $bq_r [expr {$bq_i * 700}] [expr {$bq_i * 700 + 699}]]"
    }
}
bq_emit done 1
    }
    presentation {
section basic {
  string addr
}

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
CREATE rc=0 $ tmsh -q create sys application service bnc_aq_svc template /Common/bnc_aq variables add { basic__addr { value ROOT } }
LOG(create) BQ|iapp|proc-plain|0|1 {can't read "basic__addr": no such variable}
LOG(create) BQ|iapp|proc-global|0|ROOT
LOG(create) BQ|iapp|proc-global-decl|0|ROOT
LOG(create) BQ|iapp|namespace-eval-plain|0|0 ROOT ::bnq_apl_ns
LOG(create) BQ|iapp|namespace-eval-variable|0|0 1 {can't read "basic__addr": no such variable}
LOG(create) BQ|iapp|upvar-0|0|ROOT
LOG(create) BQ|iapp|trace-is-variable|0|{} 0
LOG(create) BQ|iapp|done|1
RUN rc=0
LOG BQ|iapp|proc-plain|0|1 {can't read "basic__addr": no such variable}
LOG BQ|iapp|proc-global|0|ROOT
LOG BQ|iapp|proc-global-decl|0|ROOT
LOG BQ|iapp|namespace-eval-plain|0|0 ROOT ::bnq_apl_ns
LOG BQ|iapp|namespace-eval-variable|0|0 1 {can't read "basic__addr": no such variable}
LOG BQ|iapp|upvar-0|0|ROOT
LOG BQ|iapp|trace-is-variable|0|{} 0
LOG BQ|iapp|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

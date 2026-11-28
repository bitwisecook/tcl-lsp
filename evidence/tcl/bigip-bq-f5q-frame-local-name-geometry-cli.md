# F5 question: frame-local-name-geometry: `cli script`

## Question

`experiments/name-handling/f5/questions/frame-local-name-geometry.md`: does an empty procedure-local name shadow an empty global without changing it; does an unbound procedure read of `${}` ignore an existing empty global; are an empty formal, a `$name` formal and a `name` formal accepted and which local does each body read; is a relative `inner::value` name activation-local or namespace-owned? The compiler's frame-local name model needs the F5 answer.

Filed under [frame-local-name-geometry](../bigip/questions/frame-local-name-geometry.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The finite source is the probe the question file named, recovered from git history; it runs unchanged except that `puts [list ...]` became the context's emitter `bq_emit out [list ...]`.

## Script

```tcl-visible
cli script /Common/bnc_cq {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; puts "BQ|cli|$label|$value" }
proc script::run {} {
proc run_case {label formals body argv} {
    set createCode [catch [list proc observed $formals $body] result]
    set invokeCode unavailable
    if {$createCode == 0} {
        set invokeCode [catch [linsert $argv 0 observed] result]
    }
    bq_emit out [list $label $createCode $invokeCode $result]
    catch {rename observed {}}
}
run_case empty_bound [list {}] {return ${}} [list VALUE]
run_case empty_unbound {} {return ${}} {}
run_case empty_written {} {set {} VALUE; return ${}} {}
run_case dollar_bound [list {$name}] {return ${$name}} [list VALUE]
run_case dollar_not_bound [list name] {return ${$name}} [list VALUE]
run_case unbraced_name_not_bound [list {$name}] {return $name} [list VALUE]
run_case qualified_unbound {} {return ${inner::value}} {}
run_case qualified_written {} {set {inner::value} VALUE; return ${inner::value}} {}
set {} GLOBAL
run_case empty_local_shadow {} {set {} LOCAL; return ${}} {}
bq_emit out [list global_empty_after ${}]
run_case empty_does_not_inherit_global {} {return ${}} {}
unset {}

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
LOAD rc=1 01070712:3: /Common/bnc_cq:10: error: [undefined procedure: observed][observed]
/Common/bnc_cq:12: error: [Procs must have names][run_case empty_bound [list {}] {return ${}} [list VALUE]]
/Common/bnc_cq:13: error: [Procs must have names][run_case empty_unbound {} {return ${}} {}]
/Common/bnc_cq:14: error: [Procs must have names][run_case empty_written {} {set {} VALUE; return ${}} {}]
/Common/bnc_cq:15: error: [Procs must have names][run_case dollar_bound [list {$name}] {return ${$name}} [list VALUE]]
/Common/bnc_cq:16: error: [Procs must have names][run_case dollar_not_bound [list name] {return ${$name}} [list VALUE]]
/Common/bnc_cq:17: error: [Procs must have names][run_case unbraced_name_not_bound [list {$name}] {return $name} [list VALUE]]
/Common/bnc_cq:18: error: [Procs must have names][run_case qualified_unbound {} {return ${inner::value}} {}]
/Common/bnc_cq:19: error: [Procs must have names][run_case qualified_written {} {set {inner::value} VALUE; return ${inner::value}} {}]
/Common/bnc_cq:21: error: [Procs must have names][run_case empty_local_shadow {} {set {} LOCAL; return ${}} {}]
/Common/bnc_cq:22: error: [Procs must have names][bq_emit out [list global_empty_after ${}]]
/Common/bnc_cq:23: error: [Procs must have names][run_case empty_does_not_inherit_global {} {return ${}} {}]
/Common/bnc_cq:26: error: [Procs must have names][bq_emit done 1]


Unexpected Error: Loading configuration process failed.
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

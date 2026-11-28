# BIGIP-NAME-014: `unknown` and `namespace unknown` (iApp implementation)

## Question

Is there an `unknown` command and auto-loader in the interpreter, is `namespace unknown` absent, and does an `unknown` proc in a child interpreter receive unresolved names?

The 8.4 column of the `namespace unknown` rows in `namespace_op_vectors.txt` is a `bad option` error; `autoload_command_candidates` (`rust/tcl-syntax/src/naming/autoload.rs`) assumes an auto-loader exists only where `unknown` does.

Filed under [bigip-name-014](../bigip/questions/bigip-name-014.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a14 {
  actions { definition {
    implementation {
set bnc_id BIGIP-NAME-014
set bnc_obs {
        exists {info commands unknown}
        nsunk  {namespace unknown}
        child  {set i [interp create]; interp eval $i {proc unknown {args} {return [list UNK $args]}}; set r [interp eval $i {bnq14nosuch a b}]; interp delete $i; set r}
        auto   {list [info exists ::auto_path] [llength [info commands auto_load]]}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_7871f35e.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
}
catch {uplevel #0 $bnc_w}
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
CREATE rc=0 $ tmsh create sys application service bnc_a14_svc template /Common/bnc_a14
LOG(create) BNC|BIGIP-NAME-014|iapp|exists|0|unknown
LOG(create) BNC|BIGIP-NAME-014|iapp|nsunk|1|bad option "unknown": must be children, code, current, delete, eval, exists, export, forget, import, inscope, origin, parent, qualifiers, tail, or which
LOG(create) BNC|BIGIP-NAME-014|iapp|child|0|UNK {bnq14nosuch a b}
LOG(create) BNC|BIGIP-NAME-014|iapp|auto|0|1 1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

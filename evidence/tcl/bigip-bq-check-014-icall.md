# BIGIP-NAME-014: `unknown` and `namespace unknown` (iCall script)

## Question

Is there an `unknown` command and auto-loader in the interpreter, is `namespace unknown` absent, and does an `unknown` proc in a child interpreter receive unresolved names?

The 8.4 column of the `namespace unknown` rows in `namespace_op_vectors.txt` is a `bad option` error; `autoload_command_candidates` (`rust/tcl-syntax/src/naming/autoload.rs`) assumes an auto-loader exists only where `unknown` does.

Filed under [bigip-name-014](../bigip/questions/bigip-name-014.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iCall script context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.4 iCall wrapper, fired with `tmsh generate sys icall event`. Deviation: lines go to a file under /var/tmp instead of `tmsh::log err` (scriptd throttling).

## Script

```tcl-visible
sys icall script /Common/bnc_i14 {
  definition {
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
    set bnc_f [open /var/tmp/bnc_chk_6de2905e.out a]; puts $bnc_f "BNC|$bnc_id|icall|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
}
catch {uplevel #0 $bnc_w}
  }
}
sys icall handler triggered /Common/bnc_i14_h {
  script /Common/bnc_i14
  subscriptions { run { event-name BNC_I14 } }
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, iCall script

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `tmsh generate sys icall event`, lines the script appended to a file under `/var/tmp`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
LOG BNC|BIGIP-NAME-014|icall|exists|0|unknown
LOG BNC|BIGIP-NAME-014|icall|nsunk|1|bad option "unknown": must be children, code, current, delete, eval, exists, export, forget, import, inscope, origin, parent, qualifiers, tail, or which
LOG BNC|BIGIP-NAME-014|icall|child|0|UNK {bnq14nosuch a b}
LOG BNC|BIGIP-NAME-014|icall|auto|0|1 1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

# BIGIP-NAME-046: `call` name forms across iRules

## Question

Which target spellings does `call` accept: bare, `rule::proc`, `/partition/rule::proc`, a Tcl-rooted `::rule::proc`, a computed target?

The `call` spec gives its first argument `ArgRole::Name`; the resolver must know which spellings name a rule proc and which are refused (`rust/tcl-registry/src/commands/irules/call.rs`, `bigip-conf-tree-rs/crates/bigip-conf-tree` object-name policies in `docs/design/contracts/bigip-object-name-resolution.md`).

Filed under [bigip-name-046](../bigip/questions/bigip-name-046.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below (the check's rule text as printed, wrapped in `ltm rule` where it was a bare `when` block) was merged after its names were proved absent; Everything was deleted and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_p46 {
proc bnq46id {args} { return [list PROVIDER $args] }
}
ltm rule /Common/bnc_r46 {
proc bnq46id {args} { return [list CALLER $args] }
when RULE_INIT {
    set bnc_id BIGIP-NAME-046
    set bnc_obs {
        bare     {call bnq46id x}
        rel      {call bnc_p46::bnq46id x}
        abs      {call /Common/bnc_p46::bnq46id x}
        tclabs   {call ::bnc_p46::bnq46id x}
        selfrel  {call bnc_r46::bnq46id x}
        computed {set t /Common/bnc_p46::bnq46id; call $t {a b}}
        missing  {call bnc_p46::bnq46none}
        norule   {call bnc_none46::bnq46id}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, TMM

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `tmsh load sys config merge file`, client traffic, `/var/log/ltm`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
LOG BNC|BIGIP-NAME-046|tmm0|abs|0|PROVIDER x
LOG BNC|BIGIP-NAME-046|tmm0|bare|0|CALLER x
LOG BNC|BIGIP-NAME-046|tmm0|computed|0|PROVIDER {a b}
LOG BNC|BIGIP-NAME-046|tmm0|missing|1|proc bnq46none not found (line 1) /     invoked from within / "call bnc_p46::bnq46none" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s"
LOG BNC|BIGIP-NAME-046|tmm0|norule|1|proc bnq46id not found (line 1) /     invoked from within / "call bnc_none46::bnq46id" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s"
LOG BNC|BIGIP-NAME-046|tmm0|rel|0|PROVIDER x
LOG BNC|BIGIP-NAME-046|tmm0|selfrel|0|CALLER x
LOG BNC|BIGIP-NAME-046|tmm0|tclabs|1|proc ::bnc_p46::bnq46id - invalid namespace (line 1) /     invoked from within / "call ::bnc_p46::bnq46id x" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s"
LOG BNC|BIGIP-NAME-046|tmm1|abs|0|PROVIDER x
LOG BNC|BIGIP-NAME-046|tmm1|bare|0|CALLER x
LOG BNC|BIGIP-NAME-046|tmm1|computed|0|PROVIDER {a b}
LOG BNC|BIGIP-NAME-046|tmm1|missing|1|proc bnq46none not found (line 1) /     invoked from within / "call bnc_p46::bnq46none" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s"
LOG BNC|BIGIP-NAME-046|tmm1|norule|1|proc bnq46id not found (line 1) /     invoked from within / "call bnc_none46::bnq46id" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s"
LOG BNC|BIGIP-NAME-046|tmm1|rel|0|PROVIDER x
LOG BNC|BIGIP-NAME-046|tmm1|selfrel|0|CALLER x
LOG BNC|BIGIP-NAME-046|tmm1|tclabs|1|proc ::bnc_p46::bnq46id - invalid namespace (line 1) /     invoked from within / "call ::bnc_p46::bnq46id x" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s"
LOG BNC|BIGIP-NAME-046|tmm2|abs|0|PROVIDER x
LOG BNC|BIGIP-NAME-046|tmm2|bare|0|CALLER x
LOG BNC|BIGIP-NAME-046|tmm2|computed|0|PROVIDER {a b}
LOG BNC|BIGIP-NAME-046|tmm2|missing|1|proc bnq46none not found (line 1) /     invoked from within / "call bnc_p46::bnq46none" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s"
LOG BNC|BIGIP-NAME-046|tmm2|norule|1|proc bnq46id not found (line 1) /     invoked from within / "call bnc_none46::bnq46id" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s"
LOG BNC|BIGIP-NAME-046|tmm2|rel|0|PROVIDER x
LOG BNC|BIGIP-NAME-046|tmm2|selfrel|0|CALLER x
LOG BNC|BIGIP-NAME-046|tmm2|tclabs|1|proc ::bnc_p46::bnq46id - invalid namespace (line 1) /     invoked from within / "call ::bnc_p46::bnq46id x" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s"
LOG BNC|BIGIP-NAME-046|tmm3|abs|0|PROVIDER x
LOG BNC|BIGIP-NAME-046|tmm3|bare|0|CALLER x
LOG BNC|BIGIP-NAME-046|tmm3|computed|0|PROVIDER {a b}
LOG BNC|BIGIP-NAME-046|tmm3|missing|1|proc bnq46none not found (line 1) /     invoked from within / "call bnc_p46::bnq46none" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s"
LOG BNC|BIGIP-NAME-046|tmm3|norule|1|proc bnq46id not found (line 1) /     invoked from within / "call bnc_none46::bnq46id" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s"
LOG BNC|BIGIP-NAME-046|tmm3|rel|0|PROVIDER x
LOG BNC|BIGIP-NAME-046|tmm3|selfrel|0|CALLER x
LOG BNC|BIGIP-NAME-046|tmm3|tclabs|1|proc ::bnc_p46::bnq46id - invalid namespace (line 1) /     invoked from within / "call ::bnc_p46::bnq46id x" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s"
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

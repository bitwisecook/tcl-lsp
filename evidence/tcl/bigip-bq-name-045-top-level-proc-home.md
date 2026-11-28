# BIGIP-NAME-045: where a top-level iRule `proc` lives

## Question

bigip-name-checks BIGIP-NAME-045 and section 6 item 6: is a `proc` written at the top level of an iRule an ordinary Tcl command, and in which namespace? Can it be invoked without `call`, and does `call` see procs defined at run time? `docs/design/contracts/namespace-model.md` section 3 says a proc in rule `my_irule` becomes `::my_irule::my_helper`; the `call` spec and the workspace proc index are documented against that.

Filed under [rule-proc-home](../bigip/questions/rule-proc-home.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

The check's rule is named `/Common/bnc_r45`; this run used `/Common/bnc_ra`, so the qualified names in `which`, `listed`, `nsex` and `qualdir` say `bnc_ra`. `callq` and `where` are extra observations. Global mode is not used: each script runs with `eval` in the `RULE_INIT` frame, as the check prints it.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
proc bnq45who {} { return [list [info level] [llength [info commands bnq45who]]] }
when RULE_INIT {
    set bnc_id BIGIP-NAME-045
    set bnc_obs {
        viacall {call bnq45who}
        which   {list [namespace which -command bnq45who] [namespace which -command ::bnq45who] [namespace which -command ::bnc_ra::bnq45who]}
        listed  {list [info commands bnq45who] [info procs bnq45who] [info commands ::bnc_ra::*] [info procs ::bnc_ra::*]}
        nsex    {list [namespace exists ::bnc_ra] [namespace exists ::Common] [namespace exists ::Common::bnc_ra]}
        direct  {set h bnq45who; $h}
        qualdir {set h ::bnc_ra::bnq45who; $h}
        dyn     {set d {proc ::bnq45dyn {} {return DYN}}; uplevel #0 $d; set r [list [catch {call bnq45dyn} m] $m [catch {set h bnq45dyn; $h} m2] $m2]; rename ::bnq45dyn {}; set r}
        callq   {list [catch {call /Common/bnc_ra::bnq45who} m] $m [catch {call bnc_ra::bnq45who} m2] $m2}
        where   {list [catch {set h bnq45who; info body $h} m] [string length $m] [namespace current] [info level]}
    }
    set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
    catch {uplevel #0 $bnc_w}
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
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
LOG tmm3[3744] BNC|BIGIP-NAME-045|tmm3|viacall|0|1 0
LOG tmm[3744] BNC|BIGIP-NAME-045|tmm0|viacall|0|1 0
LOG tmm3[3744] BNC|BIGIP-NAME-045|tmm3|which|0|{} {} {}
LOG tmm3[3744] BNC|BIGIP-NAME-045|tmm3|listed|0|{} {} {} {}
LOG tmm[3744] BNC|BIGIP-NAME-045|tmm0|which|0|{} {} {}
LOG tmm3[3744] BNC|BIGIP-NAME-045|tmm3|nsex|0|0 0 0
LOG tmm[3744] BNC|BIGIP-NAME-045|tmm0|listed|0|{} {} {} {}
LOG tmm2[3744] BNC|BIGIP-NAME-045|tmm2|viacall|0|1 0
LOG tmm2[3744] BNC|BIGIP-NAME-045|tmm2|which|0|{} {} {}
LOG tmm2[3744] BNC|BIGIP-NAME-045|tmm2|listed|0|{} {} {} {}
LOG tmm2[3744] BNC|BIGIP-NAME-045|tmm2|nsex|0|0 0 0
LOG tmm2[3744] BNC|BIGIP-NAME-045|tmm2|direct|1|invalid command name "bnq45who"
LOG tmm2[3744] BNC|BIGIP-NAME-045|tmm2|qualdir|1|invalid command name "::bnc_ra::bnq45who"
LOG tmm[3744] BNC|BIGIP-NAME-045|tmm0|nsex|0|0 0 0
LOG tmm[3744] BNC|BIGIP-NAME-045|tmm0|direct|1|invalid command name "bnq45who"
LOG tmm[3744] BNC|BIGIP-NAME-045|tmm0|qualdir|1|invalid command name "::bnc_ra::bnq45who"
LOG tmm3[3744] BNC|BIGIP-NAME-045|tmm3|direct|1|invalid command name "bnq45who"
LOG tmm3[3744] BNC|BIGIP-NAME-045|tmm3|qualdir|1|invalid command name "::bnc_ra::bnq45who"
LOG tmm3[3744] BNC|BIGIP-NAME-045|tmm3|dyn|0|1 {proc bnq45dyn not found (line 1) /     invoked from within / "call bnq45dyn"} 0 DYN
LOG tmm3[3744] BNC|BIGIP-NAME-045|tmm3|callq|0|0 {1 0} 0 {1 0}
LOG tmm2[3744] BNC|BIGIP-NAME-045|tmm2|dyn|0|1 {proc bnq45dyn not found (line 1) /     invoked from within / "call bnq45dyn"} 0 DYN
LOG tmm3[3744] BNC|BIGIP-NAME-045|tmm3|where|0|1 28 :: 0
LOG tmm[3744] BNC|BIGIP-NAME-045|tmm0|dyn|0|1 {proc bnq45dyn not found (line 1) /     invoked from within / "call bnq45dyn"} 0 DYN
LOG tmm2[3744] BNC|BIGIP-NAME-045|tmm2|callq|0|0 {1 0} 0 {1 0}
LOG tmm2[3744] BNC|BIGIP-NAME-045|tmm2|where|0|1 28 :: 0
LOG tmm[3744] BNC|BIGIP-NAME-045|tmm0|callq|0|0 {1 0} 0 {1 0}
LOG tmm[3744] BNC|BIGIP-NAME-045|tmm0|where|0|1 28 :: 0
LOG tmm1[3744] BNC|BIGIP-NAME-045|tmm1|viacall|0|1 0
LOG tmm1[3744] BNC|BIGIP-NAME-045|tmm1|which|0|{} {} {}
LOG tmm1[3744] BNC|BIGIP-NAME-045|tmm1|listed|0|{} {} {} {}
LOG tmm1[3744] BNC|BIGIP-NAME-045|tmm1|nsex|0|0 0 0
LOG tmm1[3744] BNC|BIGIP-NAME-045|tmm1|direct|1|invalid command name "bnq45who"
LOG tmm1[3744] BNC|BIGIP-NAME-045|tmm1|qualdir|1|invalid command name "::bnc_ra::bnq45who"
LOG tmm1[3744] BNC|BIGIP-NAME-045|tmm1|dyn|0|1 {proc bnq45dyn not found (line 1) /     invoked from within / "call bnq45dyn"} 0 DYN
LOG tmm1[3744] BNC|BIGIP-NAME-045|tmm1|callq|0|0 {1 0} 0 {1 0}
LOG tmm1[3744] BNC|BIGIP-NAME-045|tmm1|where|0|1 28 :: 0
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

# BIGIP-NAME-047: Inside a called iRule proc

## Question

What do `namespace current`, `info level`, `namespace which` and `info procs` report inside a proc reached through `call`, and which frame does `upvar 1` reach?

Frame and namespace of a called proc decide how `upvar`/`uplevel` names in library rules are resolved (`MeasuredBigIpNameScope` in `rust/tcl-syntax/src/naming/execution_policy.rs` covers only `HTTP_REQUEST` bodies).

Filed under [bigip-name-047](../bigip/questions/bigip-name-047.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below (the check's rule text as printed, wrapped in `ltm rule` where it was a bare `when` block) was merged after its names were proved absent; a virtual server `/Common/bnc_vs` on 192.168.9.24:19912 (`tcp` and `http`, or `udp` and `dns` for a `DNS_REQUEST` rule; pool `/Common/bnc_pool` where the rule does not answer itself) attached the rule and the traffic shown was sent. Everything was deleted and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_p47 {
proc bnq47in {name} {
    upvar 1 $name v
    set v CHANGED
    set q {list [namespace current] [info level] [namespace which -command bnq47in] [info procs bnq47*] [uplevel 1 {namespace current}] [uplevel 1 {info level}]}
    return [eval $q]
}
}
ltm rule /Common/bnc_r47 {
when RULE_INIT {
    set bnq47x BEFORE
    set bnc_rc [catch {call bnc_p47::bnq47in bnq47x} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    log local0. "BNC|BIGIP-NAME-047|tmm[TMM::cmp_unit]|init|$bnc_rc|$bnc_r|$bnq47x"
}
when HTTP_REQUEST {
    set bnq47y BEFORE
    set bnc_rc [catch {call bnc_p47::bnq47in bnq47y} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    log local0. "BNC|BIGIP-NAME-047|tmm[TMM::cmp_unit]|event|$bnc_rc|$bnc_r|$bnq47y"
    HTTP::respond 200 content "BNC [TMM::cmp_unit]" Connection close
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
VIRTUAL rc=0
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' -H 'Host: bnc.example' http://192.168.9.24:19912/x
BNC 0 HTTP=200
LOG BNC|BIGIP-NAME-047|tmm0|event|0|:: 3 {} {} :: 2|CHANGED
LOG BNC|BIGIP-NAME-047|tmm0|init|0|:: 1 {} {} :: 0|CHANGED
LOG BNC|BIGIP-NAME-047|tmm1|init|0|:: 1 {} {} :: 0|CHANGED
LOG BNC|BIGIP-NAME-047|tmm2|init|0|:: 1 {} {} :: 0|CHANGED
LOG BNC|BIGIP-NAME-047|tmm3|init|0|:: 1 {} {} :: 0|CHANGED
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

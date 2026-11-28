# Shadowing: `call` against a run-time proc of the same name, and what `info procs` shows

## Question

Shadowing follow-up ([tmm-command-shadowing](../bigip/questions/tmm-command-shadowing.md)): can a run-time `proc ::p` shadow a rule proc reached through `call p`, and does `info procs` distinguish a replaced native (`::HTTP::uri`) from the native?

Filed under [tmm-command-shadowing](../bigip/questions/tmm-command-shadowing.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

The rule is not attached; `RULE_INIT` runs on every TMM. A first version called `[::p]` literally and was refused at load (`undefined procedure: ::p`), so the direct call uses a computed head. TMM was restarted immediately afterwards because the replacement persists.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
proc p {} { return rule-proc }
when RULE_INIT {
  set before [list [info procs ::HTTP::uri] [info commands ::HTTP::uri] [info procs ::p]]
  set d {proc ::HTTP::uri {} { return /shadow }; proc ::p {} { return runtime-proc }}
  set c [catch {uplevel #0 $d} r]
  set after [list [info procs ::HTTP::uri] [info commands ::HTTP::uri] [info procs ::p] [info procs ::*] [info procs ::HTTP::*]]
  set h ::p
  log local0. "BNCsx|tmm[TMM::cmp_unit]|before=$before|define=$c|after=$after|call=[call p]|direct=[$h]"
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
LOG tmm1[21850] BNCsx|tmm1|before={} ::HTTP::uri {}|define=0|after=::HTTP::uri ::HTTP::uri ::p ::p ::HTTP::uri|call=rule-proc|direct=runtime-proc
LOG tmm[21850] BNCsx|tmm0|before={} ::HTTP::uri {}|define=0|after=::HTTP::uri ::HTTP::uri ::p ::p ::HTTP::uri|call=rule-proc|direct=runtime-proc
LOG tmm2[21850] BNCsx|tmm2|before={} ::HTTP::uri {}|define=0|after=::HTTP::uri ::HTTP::uri ::p ::p ::HTTP::uri|call=rule-proc|direct=runtime-proc
LOG tmm3[21850] BNCsx|tmm3|before={} ::HTTP::uri {}|define=0|after=::HTTP::uri ::HTTP::uri ::p ::p ::HTTP::uri|call=rule-proc|direct=runtime-proc
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

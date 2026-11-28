# Double overflow in TMM `expr`

## Question

bigip-name-checks section 6 item 14: tclsh 8.4.20 raises `floating-point value too large to represent` for `expr {1e308 * 10}`; if TMM prints `Inf`, the F5 profile widens like Tcl 8.5.

Filed under [expr-double-overflow](../bigip/questions/expr-double-overflow.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

The rule is not attached to a virtual server; `RULE_INIT` runs on every TMM when it loads.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when RULE_INIT { set c [catch {expr {1e308 * 10}} r]; log local0. "BNC14|$c|$r" }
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
LOG tmm[3744] BNC14|1|floating-point value too large to represent
LOG tmm3[3744] BNC14|1|floating-point value too large to represent
LOG tmm1[3744] BNC14|1|floating-point value too large to represent
LOG tmm2[3744] BNC14|1|floating-point value too large to represent
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

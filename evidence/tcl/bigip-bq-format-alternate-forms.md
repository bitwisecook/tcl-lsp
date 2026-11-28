# `format %#x 0` and `format %#o 8` in TMM

## Question

plan Q29: what do the alternate forms print in TMM? C99 and Tcl 8.4 differ from later Tcl for zero with `%#x` and for `%#o`.

Filed under [format-alternate-forms](../bigip/questions/format-alternate-forms.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

The rule is not attached to a virtual server; `RULE_INIT` runs on every TMM when it loads.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when RULE_INIT {
set s {format %#x 0}
set c [catch {eval $s} r]
log local0. "BNC29|x0|$c|$r"
set s {format %#o 8}
set c [catch {eval $s} r]
log local0. "BNC29|o8|$c|$r"
set s {format %#x 255}
set c [catch {eval $s} r]
log local0. "BNC29|x255|$c|$r"
set s {format %#o 0}
set c [catch {eval $s} r]
log local0. "BNC29|o0|$c|$r"
set s {format %#X 255}
set c [catch {eval $s} r]
log local0. "BNC29|X255|$c|$r"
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
LOG tmm3[3744] BNC29|x0|0|0
LOG tmm3[3744] BNC29|o8|0|010
LOG tmm3[3744] BNC29|x255|0|0xff
LOG tmm3[3744] BNC29|o0|0|0
LOG tmm3[3744] BNC29|X255|0|0XFF
LOG tmm[3744] BNC29|x0|0|0
LOG tmm[3744] BNC29|o8|0|010
LOG tmm[3744] BNC29|x255|0|0xff
LOG tmm[3744] BNC29|o0|0|0
LOG tmm[3744] BNC29|X255|0|0XFF
LOG tmm1[3744] BNC29|x0|0|0
LOG tmm1[3744] BNC29|o8|0|010
LOG tmm1[3744] BNC29|x255|0|0xff
LOG tmm1[3744] BNC29|o0|0|0
LOG tmm1[3744] BNC29|X255|0|0XFF
LOG tmm2[3744] BNC29|x0|0|0
LOG tmm2[3744] BNC29|o8|0|010
LOG tmm2[3744] BNC29|x255|0|0xff
LOG tmm2[3744] BNC29|o0|0|0
LOG tmm2[3744] BNC29|X255|0|0XFF
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

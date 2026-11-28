# `format %c` of a negative value in TMM

## Question

plan Q27: `format %c -383` gives two characters under `tmm` (hex `fe81` was reported) where tclsh 8.4.20 gives one. What exactly does TMM 21.1 produce for negative and large `%c` operands? The answer decides the constant folder's `format` model for `f5-irules`.

Filed under [format-c-negative](../bigip/questions/format-c-negative.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

The rule is not attached to a virtual server; `RULE_INIT` runs on every TMM when it loads.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when RULE_INIT {
foreach v {65 -1 -383 -127 255 256 65535 65536 -65536} {
set c [catch {format %c $v} r]
binary scan $r H* h
log local0. "BNC27|$v|$c|[string length $r]|$h"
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
LOG tmm2[3744] BNC27|65|0|1|41
LOG tmm3[3744] BNC27|65|0|1|41
LOG tmm3[3744] BNC27|-1|0|2|ffbf
LOG tmm3[3744] BNC27|-383|0|2|fa81
LOG tmm3[3744] BNC27|-127|0|2|fe81
LOG tmm3[3744] BNC27|255|0|1|ff
LOG tmm3[3744] BNC27|256|0|1|00
LOG tmm3[3744] BNC27|65535|0|1|ff
LOG tmm3[3744] BNC27|65536|0|1|fd
LOG tmm3[3744] BNC27|-65536|0|1|00
LOG tmm2[3744] BNC27|-1|0|2|ffbf
LOG tmm2[3744] BNC27|-383|0|2|fa81
LOG tmm2[3744] BNC27|-127|0|2|fe81
LOG tmm2[3744] BNC27|255|0|1|ff
LOG tmm2[3744] BNC27|256|0|1|00
LOG tmm2[3744] BNC27|65535|0|1|ff
LOG tmm2[3744] BNC27|65536|0|1|fd
LOG tmm2[3744] BNC27|-65536|0|1|00
LOG tmm[3744] BNC27|65|0|1|41
LOG tmm[3744] BNC27|-1|0|2|ffbf
LOG tmm[3744] BNC27|-383|0|2|fa81
LOG tmm[3744] BNC27|-127|0|2|fe81
LOG tmm[3744] BNC27|255|0|1|ff
LOG tmm[3744] BNC27|256|0|1|00
LOG tmm[3744] BNC27|65535|0|1|ff
LOG tmm[3744] BNC27|65536|0|1|fd
LOG tmm[3744] BNC27|-65536|0|1|00
LOG tmm1[3744] BNC27|65|0|1|41
LOG tmm1[3744] BNC27|-1|0|2|ffbf
LOG tmm1[3744] BNC27|-383|0|2|fa81
LOG tmm1[3744] BNC27|-127|0|2|fe81
LOG tmm1[3744] BNC27|255|0|1|ff
LOG tmm1[3744] BNC27|256|0|1|00
LOG tmm1[3744] BNC27|65535|0|1|ff
LOG tmm1[3744] BNC27|65536|0|1|fd
LOG tmm1[3744] BNC27|-65536|0|1|00
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

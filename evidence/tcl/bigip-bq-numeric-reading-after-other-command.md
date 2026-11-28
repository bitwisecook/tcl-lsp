# A source literal read numerically after another command read it

## Question

bigip-name-checks section 6 item 17: on tclsh 8.4.20 to 9.1.0 the numeric reading of a variable holding a source literal follows its string whatever read it first. tclsh 8.4.20 prints `2` for the first five and `9` for the sixth. If TMM prints `2.0` for any, F5 must keep declining the fold.

Filed under [numeric-reading-after-other-command](../bigip/questions/numeric-reading-after-other-command.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

Run in `RULE_INIT` rather than the `HTTP_REQUEST` the check names; the rule is not attached.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
proc g {} {format %f 1}
when RULE_INIT {
set a 1; format %f $a; log local0. "BNC17n|f|[expr {$a + 1}]"
set a 1; format %e $a; log local0. "BNC17n|e|[expr {$a + 1}]"
set a 1; lsort -real [list $a 0]; log local0. "BNC17n|lsort|[expr {$a + 1}]"
set a 1; binary format d $a; log local0. "BNC17n|binary|[expr {$a + 1}]"
set a 1; expr {double($a)}; log local0. "BNC17n|double|[expr {$a + 1}]"
set a 010; format %f $a; log local0. "BNC17n|octal|[expr {$a + 1}]"
call g; set a 1; format %f $a; log local0. "BNC17n|after-call|[expr {$a + 1}]"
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
LOG tmm2[3744] BNC17n|f|2
LOG tmm1[3744] BNC17n|f|2
LOG tmm1[3744] BNC17n|e|2
LOG tmm1[3744] BNC17n|lsort|2
LOG tmm1[3744] BNC17n|binary|2
LOG tmm1[3744] BNC17n|double|2
LOG tmm1[3744] BNC17n|octal|9
LOG tmm1[3744] BNC17n|after-call|2
LOG tmm[3744] BNC17n|f|2
LOG tmm[3744] BNC17n|e|2
LOG tmm[3744] BNC17n|lsort|2
LOG tmm[3744] BNC17n|binary|2
LOG tmm[3744] BNC17n|double|2
LOG tmm[3744] BNC17n|octal|9
LOG tmm[3744] BNC17n|after-call|2
LOG tmm3[3744] BNC17n|f|2
LOG tmm3[3744] BNC17n|e|2
LOG tmm3[3744] BNC17n|lsort|2
LOG tmm3[3744] BNC17n|binary|2
LOG tmm3[3744] BNC17n|double|2
LOG tmm3[3744] BNC17n|octal|9
LOG tmm3[3744] BNC17n|after-call|2
LOG tmm2[3744] BNC17n|e|2
LOG tmm2[3744] BNC17n|lsort|2
LOG tmm2[3744] BNC17n|binary|2
LOG tmm2[3744] BNC17n|double|2
LOG tmm2[3744] BNC17n|octal|9
LOG tmm2[3744] BNC17n|after-call|2
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

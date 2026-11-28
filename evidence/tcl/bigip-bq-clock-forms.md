# `clock add`, `clock format %Ez` and `clock scan -format` in TMM

## Question

plan Q30: which `clock` subcommands and options exist in TMM? `clock add` and `clock scan -format` are Tcl 8.5; `%Ez` is a Tcl 8.5 format group.

Filed under [clock-forms](../bigip/questions/clock-forms.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

The rule is not attached to a virtual server; `RULE_INIT` runs on every TMM when it loads.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when RULE_INIT {
set s {clock add 0 1 day}
set c [catch {eval $s} r]
log local0. "BNC30|add|$c|$r"
set s {clock format 0 -format %Ez -gmt 1}
set c [catch {eval $s} r]
log local0. "BNC30|format-Ez|$c|$r"
set s {clock format 86400 -format {%Y-%m-%d %H:%M:%S} -gmt 1}
set c [catch {eval $s} r]
log local0. "BNC30|format-basic|$c|$r"
set s {clock scan {2026-01-02} -format {%Y-%m-%d} -gmt 1}
set c [catch {eval $s} r]
log local0. "BNC30|scan-format|$c|$r"
set s {clock scan {2026-01-02 00:00:00} -gmt 1}
set c [catch {eval $s} r]
log local0. "BNC30|scan-free|$c|$r"
set s {string is integer [clock milliseconds]}
set c [catch {eval $s} r]
log local0. "BNC30|milliseconds|$c|$r"
set s {string is integer [clock microseconds]}
set c [catch {eval $s} r]
log local0. "BNC30|microseconds|$c|$r"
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
LOG tmm3[3744] BNC30|add|1|bad option "add": must be clicks, format, scan, or seconds
LOG tmm3[3744] BNC30|format-Ez|0|+0000
LOG tmm3[3744] BNC30|format-basic|0|1970-01-02 00:00:00
LOG tmm2[3744] BNC30|add|1|bad option "add": must be clicks, format, scan, or seconds
LOG tmm2[3744] BNC30|format-Ez|0|+0000
LOG tmm3[3744] BNC30|scan-format|1|bad switch "-format": must be -base or -gmt
LOG tmm3[3744] BNC30|scan-free|0|1767312000
LOG tmm2[3744] BNC30|format-basic|0|1970-01-02 00:00:00
LOG tmm2[3744] BNC30|scan-format|1|bad switch "-format": must be -base or -gmt
LOG tmm3[3744] BNC30|milliseconds|1|bad option "milliseconds": must be clicks, format, scan, or seconds
LOG tmm3[3744] BNC30|microseconds|1|bad option "microseconds": must be clicks, format, scan, or seconds
LOG tmm2[3744] BNC30|scan-free|0|1767312000
LOG tmm2[3744] BNC30|milliseconds|1|bad option "milliseconds": must be clicks, format, scan, or seconds
LOG tmm2[3744] BNC30|microseconds|1|bad option "microseconds": must be clicks, format, scan, or seconds
LOG tmm[3744] BNC30|add|1|bad option "add": must be clicks, format, scan, or seconds
LOG tmm[3744] BNC30|format-Ez|0|+0000
LOG tmm[3744] BNC30|format-basic|0|1970-01-02 00:00:00
LOG tmm[3744] BNC30|scan-format|1|bad switch "-format": must be -base or -gmt
LOG tmm[3744] BNC30|scan-free|0|1767312000
LOG tmm[3744] BNC30|milliseconds|1|bad option "milliseconds": must be clicks, format, scan, or seconds
LOG tmm[3744] BNC30|microseconds|1|bad option "microseconds": must be clicks, format, scan, or seconds
LOG tmm1[3744] BNC30|add|1|bad option "add": must be clicks, format, scan, or seconds
LOG tmm1[3744] BNC30|format-Ez|0|+0000
LOG tmm1[3744] BNC30|format-basic|0|1970-01-02 00:00:00
LOG tmm1[3744] BNC30|scan-format|1|bad switch "-format": must be -base or -gmt
LOG tmm1[3744] BNC30|scan-free|0|1767312000
LOG tmm1[3744] BNC30|milliseconds|1|bad option "milliseconds": must be clicks, format, scan, or seconds
LOG tmm1[3744] BNC30|microseconds|1|bad option "microseconds": must be clicks, format, scan, or seconds
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

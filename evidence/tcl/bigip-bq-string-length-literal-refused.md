# The literal character-count rule that the loader refused

## Question

plan Q28: the literal form of the character-count probe; recorded because the loader refused it.

Filed under [string-character-model](../bigip/questions/string-character-model.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

The rule is not attached to a virtual server; `RULE_INIT` runs on every TMM when it loads.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when RULE_INIT {
set s [encoding convertfrom utf-8 "\xF0\x9F\x98\x80"]
scan [string index $s 0] %c f
log local0. "BNC28L|[string length $s]|$f"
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
TCLERR TCL error: /Common/bnc_ra <RULE_INIT> - invalid command name "encoding"     while executing "encoding convertfrom utf-8 "\xF0\x9F\x98\x80""
TCLERR TCL error: /Common/bnc_ra <RULE_INIT> - invalid command name "encoding"     while executing "encoding convertfrom utf-8 "\xF0\x9F\x98\x80""
TCLERR TCL error: /Common/bnc_ra <RULE_INIT> - invalid command name "encoding"     while executing "encoding convertfrom utf-8 "\xF0\x9F\x98\x80""
TCLERR TCL error: /Common/bnc_ra <RULE_INIT> - invalid command name "encoding"     while executing "encoding convertfrom utf-8 "\xF0\x9F\x98\x80""
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

# Rule loader through REST: a bmp 3 byte UTF-8 literal

## Question

plan Q28: the tmsh-loaded rule with a 2- or 3-byte UTF-8 literal was refused with `braces are required around the expression` while a 4-byte literal loaded. Does mcpd's rule loader give the same answer when the definition arrives through iControl REST, without the tmsh configuration parser?

Filed under [string-character-model](../bigip/questions/string-character-model.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

Created with an iControl REST `POST /mgmt/tm/ltm/rule` (`apiAnonymous`) on the appliance's local port; `REST <status>` is the HTTP status and message. The bytes sent are the UTF-8 encoding shown.

## Script

```tcl-visible
when RULE_INIT { set s "中"; log local0. "BNC28r|bmp-3-byte|[string length $s]|[string bytelength $s]" }⟦EOF⟧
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
REST rc=200
LOG tmm3[3744] BNC28r|bmp-3-byte|2|2
LOG tmm1[3744] BNC28r|bmp-3-byte|2|2
LOG tmm[3744] BNC28r|bmp-3-byte|2|2
LOG tmm2[3744] BNC28r|bmp-3-byte|2|2
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

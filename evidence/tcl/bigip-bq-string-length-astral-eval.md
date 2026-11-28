# Character counts of BMP and astral strings in TMM, script held in a variable

## Question

plan Q28 (TMM half) and bigip-name-checks section 6 item 11 (issue #2151): what does `string length` count for a 4-byte UTF-8 character and for BMP characters, and what does `scan %c` return for the first character? `4 240` means `BmpCharsElseUtf8Bytes` (stock 8.4.20), `2 55357` `Utf16CodeUnits` (the current `Family::F5Irules` value, unmeasured), `1 128512` neither. A literal version of this rule was refused at load with `braces are required around the expression`, so the scripts are held in variables.

Filed under [string-character-model](../bigip/questions/string-character-model.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

The rule is not attached to a virtual server; `RULE_INIT` runs on every TMM when it loads.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when RULE_INIT {
set s {set s [encoding convertfrom utf-8 "\xF0\x9F\x98\x80"]; scan [string index $s 0] %c f; list [string length $s] $f}
set c [catch {eval $s} r]
log local0. "BNC28|astral|$c|$r"
set s {set s "\u00e9\u4e2d"; scan [string index $s 1] %c f; list [string length $s] $f [string bytelength $s]}
set c [catch {eval $s} r]
log local0. "BNC28|bmp-escape|$c|$r"
set s {set s "é中😀"; list [string length $s] [string bytelength $s]}
set c [catch {eval $s} r]
log local0. "BNC28|literal-utf8|$c|$r"
set s {set s "😀"; scan [string index $s 0] %c f; list [string length $s] $f}
set c [catch {eval $s} r]
log local0. "BNC28|emoji-literal-index|$c|$r"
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
LOAD rc=1 01070151:3: Rule [/Common/bnc_ra] error: /Common/bnc_ra:1: error: [braces are required around the expression][when RULE_INIT {
set s {set s [encoding convertfrom utf-8 "\xF0\x9F\x98\x80"]; scan [string index $s 0] %c f; list [string length $s] $f}
set c [catch {eval $s} r]
log local0. "BNC28|astral|$c|$r"
set s {set s "\u00e9\u4e2d"; scan [string index $s 1] %c f; list [string length $s] $f [string bytelength $s]}
set c [catch {eval $s} r]
log local0. "BNC28|bmp-escape|$c|$r"
set s {set s "é中😀"; list [string length $s] [string bytelength $s]}
set c [catch {eval $s} r]
log local0. "BNC28|literal-utf8|$c|$r"
set s {set s "😀"; scan [string index $s 0] %c f; list [string length $s] $f}
set c [catch {eval $s} r]
log local0. "BNC28|emoji-literal-index|$c|$r"
}]

Unexpected Error: Loading configuration process failed.
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

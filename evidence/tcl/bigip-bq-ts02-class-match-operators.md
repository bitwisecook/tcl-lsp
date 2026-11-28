# TS-02: `class match` operators and `--`

## Question

bigip-name-checks section 6 item 20 (TS-02), test `live_session_class_match_honours_every_operator`: what does `class match` return for each operator against a string data group, and does `--` end the option scan for a value that begins with `-`?

Filed under [ts02-class-match-operators](../bigip/questions/ts02-class-match-operators.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap, no pool then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

The data group `/Common/bnc_dg` (type string) holds `abc`, `/x` and `-dash`; it was created in the same merge as the rule (shown in the script) and deleted afterwards.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST {
foreach v {abc ab xabc /x/y -dash} {
set out {}
foreach op {equals starts_with ends_with contains} { lappend out "$op=[catch {class match $v $op bnc_dg} r]:$r" }
lappend out "dashdash=[catch {class match -- $v equals bnc_dg} r]:$r"
regsub -all {[\r\n]+} [join $out |] { / } out
log local0. "BNCts02|$v|$out"
}
HTTP::respond 200 content ok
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
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/x
ok HTTP=200
LOG tmm3[3744] BNCts02|abc|equals=0:1|starts_with=0:1|ends_with=0:1|contains=0:1|dashdash=0:1
LOG tmm3[3744] BNCts02|ab|equals=0:0|starts_with=0:0|ends_with=0:0|contains=0:0|dashdash=0:0
LOG tmm3[3744] BNCts02|xabc|equals=0:0|starts_with=0:0|ends_with=0:1|contains=0:1|dashdash=0:0
LOG tmm3[3744] BNCts02|/x/y|equals=0:0|starts_with=0:1|ends_with=0:0|contains=0:1|dashdash=0:0
LOG tmm3[3744] BNCts02|-dash|equals=1:bad option "-dash": must be -all, -index, -element, -list, -name, or -value|starts_with=1:bad option "-dash": must be -all, -index, -element, -list, -name, or -value|ends_with=1:bad option "-dash": must be -all, -index, -element, -list, -name, or -value|contains=1:bad option "-dash": must be -all, -index, -element, -list, -name, or -value|dashdash=0:1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

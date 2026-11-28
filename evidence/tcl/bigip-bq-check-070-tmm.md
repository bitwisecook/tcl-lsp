# BIGIP-NAME-070: A backslash inside a braced argument

## Question

Does TMM pass the backslashes of a braced argument through unchanged, as Tcl 8.4 does (in a brace group only backslash-newline is replaced)?

`vendor_source_literal_units` (`rust/tcl-syntax/src/naming/vendor_source.rs`) reads a braced word that holds a backslash and no backslash-newline as its content bytes, so a handler's `regsub -all {[][{}()*+?.\\^$|]} $s {\\&}` is recognised as the regex-escaping form (the `REGEX_LITERAL` colour behind T103 suppression and T106) and a braced pattern ends the T102 option scan. Read it together with item 11 of §6 (issue #2151, the F5 string character model): both concern the bytes TMM keeps for a word.

Filed under [bigip-name-070](../bigip/questions/bigip-name-070.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below (the check's rule text as printed, wrapped in `ltm rule` where it was a bare `when` block) was merged after its names were proved absent; a virtual server `/Common/bnc_vs` on 192.168.9.24:19912 (`tcp` and `http`, or `udp` and `dns` for a `DNS_REQUEST` rule; pool `/Common/bnc_pool` where the rule does not answer itself) attached the rule and the traffic shown was sent. Everything was deleted and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_r70 {
when HTTP_REQUEST {
    set bnc_id BIGIP-NAME-070
    log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|len|[string length {a\\b}]"
    binary scan {a\\b} H* bnc_h
    log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|hex|$bnc_h"
    log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|quote|[regsub -all {[][{}()*+?.\\^$|]} a.b {\\&}]"
    log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|cont|[string length {a\
b}]"
    HTTP::respond 200 content "BNC $bnc_id [TMM::cmp_unit]" Connection close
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
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' -H 'Host: bnc.example' http://192.168.9.24:19912/x
BNC BIGIP-NAME-070 2 HTTP=200
LOG BNC|BIGIP-NAME-070|tmm2|cont|3
LOG BNC|BIGIP-NAME-070|tmm2|hex|615c5c62
LOG BNC|BIGIP-NAME-070|tmm2|len|4
LOG BNC|BIGIP-NAME-070|tmm2|quote|a\.b
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

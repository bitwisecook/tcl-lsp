# BIGIP-NAME-058: `table` keys are not Tcl names

## Question

Are `table` keys and subtable names opaque strings that create no Tcl variable or namespace, whatever characters they contain?

Keeps the variable-name layer out of `table` operands: the registry `table` spec (`rust/tcl-registry/src/commands/irules/table.rs`) must not give its key an `ArgRole` that the naming layer parses as `name(index)` or as a qualified name.

Filed under [bigip-name-058](../bigip/questions/bigip-name-058.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below (the check's rule text as printed, wrapped in `ltm rule` where it was a bare `when` block) was merged after its names were proved absent; a virtual server `/Common/bnc_vs` on 192.168.9.24:19912 (`tcp` and `http`, or `udp` and `dns` for a `DNS_REQUEST` rule; pool `/Common/bnc_pool` where the rule does not answer itself) attached the rule and the traffic shown was sent. Everything was deleted and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_r58 {
when HTTP_REQUEST {
    set bnc_id BIGIP-NAME-058
    set bnc_obs {
        set    {table set -subtable bnq58 {a::b(c) d} V 60; table lookup -subtable bnq58 {a::b(c) d}}
        keys   {table keys -subtable bnq58}
        notvar {list [info exists {a::b(c) d}] [info exists ::bnq58] [namespace exists ::bnq58]}
        del    {table delete -subtable bnq58 -all; table keys -subtable bnq58 -count}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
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
BNC BIGIP-NAME-058 2 HTTP=200
LOG BNC|BIGIP-NAME-058|tmm2|del|0|0
LOG BNC|BIGIP-NAME-058|tmm2|keys|0|{a::b(c) d}
LOG BNC|BIGIP-NAME-058|tmm2|notvar|0|0 0 0
LOG BNC|BIGIP-NAME-058|tmm2|set|0|V
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

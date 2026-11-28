# BIGIP-NAME-073: Is there an `env` array in TMM

## Question

Does `::env` exist in TMM, and if so what does it hold?

`env` is a taint source under the Tcl releases (tclsh 8.4.20 to 9.1.0 print `1` for `info exists env` at file level); the test `it_3 taint::sources::special_variable_sources::env_is_not_a_source_in_irules` claims it is not one under f5-irules. Not measured.

Filed under [bigip-name-073](../bigip/questions/bigip-name-073.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below (the check's rule text as printed, wrapped in `ltm rule` where it was a bare `when` block) was merged after its names were proved absent; a virtual server `/Common/bnc_vs` on 192.168.9.24:19912 (`tcp` and `http`, or `udp` and `dns` for a `DNS_REQUEST` rule; pool `/Common/bnc_pool` where the rule does not answer itself) attached the rule and the traffic shown was sent. Everything was deleted and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_r73 {
when RULE_INIT { log local0. "BNC|BIGIP-NAME-073|init|[info exists ::env]|[expr {[info exists ::env] ? [array size ::env] : {}}]" }
when HTTP_REQUEST { log local0. "BNC|BIGIP-NAME-073|req|[info exists ::env]" }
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
backend /x Host=bnc.example|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
LOG BNC|BIGIP-NAME-073|init|0|
LOG BNC|BIGIP-NAME-073|req|0
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

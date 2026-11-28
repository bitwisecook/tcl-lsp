# BIGIP-NAME-074: A `switch` subject that begins with `-` and no `--`

## Question

In TMM, is the first word of `switch $mode {…}` read as an option when `$mode` begins with `-`, as tclsh 8.4 reads it, or always as the subject, as 8.5 and later read a two-word `switch`?

Under the 8.4 reading the clause list has no single layout, so the analysis does not lower its arms and cannot see a `set debug 1` inside them. IRULE5001 then treats the debug-flag index as open and stays quiet (ruling recorded in the test-scrub README). The test `analyser::irules_event_checks::tests::irule5001_quiet_for_flag_set_in_a_switch_arm_of_a_setup_event` depends on it. Not measured.

Filed under [bigip-name-074](../bigip/questions/bigip-name-074.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below (the check's rule text as printed, wrapped in `ltm rule` where it was a bare `when` block) was merged after its names were proved absent; a virtual server `/Common/bnc_vs` on 192.168.9.24:19912 (`tcp` and `http`, or `udp` and `dns` for a `DNS_REQUEST` rule; pool `/Common/bnc_pool` where the rule does not answer itself) attached the rule and the traffic shown was sent. Everything was deleted and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_r74 {
when CLIENT_ACCEPTED {
    set mode -glob
    log local0. "BNC|BIGIP-NAME-074|dash|[catch {switch $mode {-glob {set r arm} default {set r dflt}}} m]|$m"
    set mode loud
    log local0. "BNC|BIGIP-NAME-074|plain|[switch $mode {loud {set r arm} default {set r dflt}}]"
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
backend /x Host=bnc.example|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
LOG BNC|BIGIP-NAME-074|dash|1|bad option "-glob {set r arm} default {set r dflt}": must be -exact, -glob, -regexp, or --
LOG BNC|BIGIP-NAME-074|plain|arm
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

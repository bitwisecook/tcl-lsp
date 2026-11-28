# BIGIP-NAME-056: Subcommand abbreviation in iRules commands

## Question

Do iRules commands accept unique prefixes of their subcommands, and can a command name itself be abbreviated?

The registry stores subcommands by full name (`rust/tcl-registry/src/commands/irules/`); if TMM accepts prefixes the analyser must not flag them, and if it does not, `OptionSpec::min_abbrev` must stay unset for them.

Filed under [bigip-name-056](../bigip/questions/bigip-name-056.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below (the check's rule text as printed, wrapped in `ltm rule` where it was a bare `when` block) was merged after its names were proved absent; a virtual server `/Common/bnc_vs` on 192.168.9.24:19912 (`tcp` and `http`, or `udp` and `dns` for a `DNS_REQUEST` rule; pool `/Common/bnc_pool` where the rule does not answer itself) attached the rule and the traffic shown was sent. Everything was deleted and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_r56 {
when HTTP_REQUEST {
    set bnc_id BIGIP-NAME-056
    set bnc_obs {
        full    {HTTP::header value Host}
        abbr    {HTTP::header val Host}
        names   {llength [HTTP::header names]}
        nam     {llength [HTTP::header nam]}
        cmdabbr {set h HTTP::head; $h value Host}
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
BNC BIGIP-NAME-056 0 HTTP=200
LOG BNC|BIGIP-NAME-056|tmm0|abbr|0|
LOG BNC|BIGIP-NAME-056|tmm0|cmdabbr|1|invalid command name "HTTP::head"
LOG BNC|BIGIP-NAME-056|tmm0|full|0|bnc.example
LOG BNC|BIGIP-NAME-056|tmm0|names|0|4
LOG BNC|BIGIP-NAME-056|tmm0|nam|0|0
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

# BIGIP-NAME-049: `static::` across events, procs and TMMs

## Question

Is a `static::` variable set in `RULE_INIT` readable in a traffic event and inside a proc on every TMM, under each spelling?

CMP behaviour of `static::` is modelled by `AuthoredTmmStaticPolicy::RuleInitPublication`; the spellings accepted by `$` substitution decide what the analyser links to the `RULE_INIT` definition.

Filed under [bigip-name-049](../bigip/questions/bigip-name-049.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below (the check's rule text as printed, wrapped in `ltm rule` where it was a bare `when` block) was merged after its names were proved absent; a virtual server `/Common/bnc_vs` on 192.168.9.24:19912 (`tcp` and `http`, or `udp` and `dns` for a `DNS_REQUEST` rule; pool `/Common/bnc_pool` where the rule does not answer itself) attached the rule and the traffic shown was sent. Everything was deleted and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_r49 {
when RULE_INIT { set static::bnq49 INIT }
when HTTP_REQUEST {
    set bnc_id BIGIP-NAME-049
    set bnc_obs {
        event  {set static::bnq49}
        abs    {set ::static::bnq49}
        inproc {proc ::bnq49p {} {return $static::bnq49}; set r [::bnq49p]; rename ::bnq49p {}; set r}
        dollar {set r "$static::bnq49,${static::bnq49},$::static::bnq49"}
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
TRAFFIC rc=0 $ for i in $(seq 1 16); do curl -s -m3 -o /dev/null http://192.168.9.24:19912/s$i; done
LOG BNC|BIGIP-NAME-049|tmm0|abs|0|INIT
LOG BNC|BIGIP-NAME-049|tmm0|dollar|0|INIT,INIT,INIT
LOG BNC|BIGIP-NAME-049|tmm0|event|0|INIT
LOG BNC|BIGIP-NAME-049|tmm0|inproc|0|INIT
LOG BNC|BIGIP-NAME-049|tmm1|abs|0|INIT
LOG BNC|BIGIP-NAME-049|tmm1|dollar|0|INIT,INIT,INIT
LOG BNC|BIGIP-NAME-049|tmm1|event|0|INIT
LOG BNC|BIGIP-NAME-049|tmm1|inproc|0|INIT
LOG BNC|BIGIP-NAME-049|tmm2|abs|0|INIT
LOG BNC|BIGIP-NAME-049|tmm2|dollar|0|INIT,INIT,INIT
LOG BNC|BIGIP-NAME-049|tmm2|event|0|INIT
LOG BNC|BIGIP-NAME-049|tmm2|inproc|0|INIT
LOG BNC|BIGIP-NAME-049|tmm3|abs|0|INIT
LOG BNC|BIGIP-NAME-049|tmm3|dollar|0|INIT,INIT,INIT
LOG BNC|BIGIP-NAME-049|tmm3|event|0|INIT
LOG BNC|BIGIP-NAME-049|tmm3|inproc|0|INIT
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

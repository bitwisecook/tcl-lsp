# BIGIP-NAME-055: renaming `IP::tos` and back on every TMM

## Question

bigip-name-checks BIGIP-NAME-055: can a built-in iRules command be renamed at run time, and does the old name stop resolving? If so, a run-time `rename` invalidates the registry's static binding for that name on that TMM. The owner permitted destructive checks on the lab unit on 2026-11-28.

Filed under [owner-destructive-rename](../bigip/questions/owner-destructive-rename.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

The check's text exactly, in an unattached rule. TMM was restarted afterwards as a precaution.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when RULE_INIT {
    set bnc_id BIGIP-NAME-055
    set bnc_obs {
        ren {set c [catch {rename ::IP::tos ::bnc_keep55} m]; set w [list [namespace which -command ::IP::tos] [namespace which -command ::bnc_keep55]]; set b [catch {rename ::bnc_keep55 ::IP::tos} m2]; list $c $m $w $b $m2 [namespace which -command ::IP::tos]}
    }
    set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
    catch {uplevel #0 $bnc_w}
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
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
LOG tmm[12823] BNC|BIGIP-NAME-055|tmm0|ren|0|0 {} {{} ::bnc_keep55} 0 {} ::IP::tos
LOG tmm3[12823] BNC|BIGIP-NAME-055|tmm3|ren|0|0 {} {{} ::bnc_keep55} 0 {} ::IP::tos
LOG tmm2[12823] BNC|BIGIP-NAME-055|tmm2|ren|0|0 {} {{} ::bnc_keep55} 0 {} ::IP::tos
LOG tmm1[12823] BNC|BIGIP-NAME-055|tmm1|ren|0|0 {} {{} ::bnc_keep55} 0 {} ::IP::tos
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

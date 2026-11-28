# F5 question: frame-local-name-geometry, compiled iRule channel

## Question

`experiments/name-handling/f5/questions/frame-local-name-geometry.md`, last question: do the interpreted and compiled iRule channels give the same results? The interpreted channel (source carried as hexadecimal and evaluated at run time) is `bigip-bq-f5q-frame-local-name-geometry-tmm.md`. Here each case's procedure is a literal top-level rule `proc` with the case's formals and body, compiled by the rule loader, and `RULE_INIT` reaches it with `call`.

Filed under [frame-local-name-geometry](../bigip/questions/frame-local-name-geometry.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. Each case was its own rule `/Common/bnc_ra` (the fragments below, merged one at a time, in order), unattached, so its `RULE_INIT` ran on every TMM; the rule was deleted and proved absent before the next. The configuration was never saved.

`=== case` lines give the load result of that case's rule; `LOG` lines its `RULE_INIT` result (collapsed across TMMs).

## Script

```tcl-visible
# rule for case empty_bound
ltm rule /Common/bnc_ra {
proc observed {{}} {return ${}}
when RULE_INIT { set c [catch {call observed VALUE} r]; log local0. "BNCfl|empty_bound|$c|$r" }
}
# rule for case empty_unbound
ltm rule /Common/bnc_ra {
proc observed {} {return ${}}
when RULE_INIT { set c [catch {call observed} r]; log local0. "BNCfl|empty_unbound|$c|$r" }
}
# rule for case empty_written
ltm rule /Common/bnc_ra {
proc observed {} {set {} VALUE; return ${}}
when RULE_INIT { set c [catch {call observed} r]; log local0. "BNCfl|empty_written|$c|$r" }
}
# rule for case dollar_bound
ltm rule /Common/bnc_ra {
proc observed {{$name}} {return ${$name}}
when RULE_INIT { set c [catch {call observed VALUE} r]; log local0. "BNCfl|dollar_bound|$c|$r" }
}
# rule for case dollar_not_bound
ltm rule /Common/bnc_ra {
proc observed {name} {return ${$name}}
when RULE_INIT { set c [catch {call observed VALUE} r]; log local0. "BNCfl|dollar_not_bound|$c|$r" }
}
# rule for case unbraced_name_not_bound
ltm rule /Common/bnc_ra {
proc observed {{$name}} {return $name}
when RULE_INIT { set c [catch {call observed VALUE} r]; log local0. "BNCfl|unbraced_name_not_bound|$c|$r" }
}
# rule for case qualified_unbound
ltm rule /Common/bnc_ra {
proc observed {} {return ${inner::value}}
when RULE_INIT { set c [catch {call observed} r]; log local0. "BNCfl|qualified_unbound|$c|$r" }
}
# rule for case qualified_written
ltm rule /Common/bnc_ra {
proc observed {} {set {inner::value} VALUE; return ${inner::value}}
when RULE_INIT { set c [catch {call observed} r]; log local0. "BNCfl|qualified_written|$c|$r" }
}
# rule for case empty_local_shadow
ltm rule /Common/bnc_ra {
proc observed {} {set {} LOCAL; return ${}}
when RULE_INIT { set c [catch {call observed} r]; log local0. "BNCfl|empty_local_shadow|$c|$r" }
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
=== empty_bound: LOAD rc=0
LOG BNCfl|empty_bound|1|proc observed not found (line 1)     invoked from within "call observed VALUE"
=== empty_unbound: LOAD rc=0
LOG BNCfl|empty_unbound|1|can't read "": no such variable
=== empty_written: LOAD rc=0
LOG BNCfl|empty_written|0|VALUE
=== dollar_bound: LOAD rc=0
LOG BNCfl|dollar_bound|0|VALUE
=== dollar_not_bound: LOAD rc=0
LOG BNCfl|dollar_not_bound|1|can't read "$name": no such variable
=== unbraced_name_not_bound: LOAD rc=0
LOG BNCfl|unbraced_name_not_bound|1|can't read "name": no such variable
=== qualified_unbound: LOAD rc=0
LOG BNCfl|qualified_unbound|1|can't read "inner::value": no such variable
=== qualified_written: LOAD rc=0
LOG BNCfl|qualified_written|1|can't set "inner::value": parent namespace doesn't exist
=== empty_local_shadow: LOAD rc=0
LOG BNCfl|empty_local_shadow|0|LOCAL
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

# F5 question: original-formal-name-source: TMM `RULE_INIT`

## Question

`experiments/name-handling/f5/questions/original-formal-name-source.md`: what exact decoded parameter names does `info args` report for each quoted, defaulted or escaped formal-list form, and does a repeated definition affect only the current command?

Filed under [original-formal-name-source](../bigip/questions/original-formal-name-source.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The finite source is the probe the question file named, recovered from git history; it runs unchanged except that `puts [list ...]` became the context's emitter `bq_emit out [list ...]`. In TMM the adapted source and its emitter are carried as hexadecimal and evaluated at the global level from `RULE_INIT`, because the rule loader refuses a literal `proc` inside a `when` body.

## Script

```tcl-visible
ltm rule /Common/bnc_rq {
when RULE_INIT {
    set bq_src [binary format H* 70726f632062715f656d6974207b6c6162656c2076616c75657d207b20726567737562202d616c6c207b5b5c725c6e5d2b7d202476616c7565207b202f207d2076616c75653b206c6f67206c6f63616c302e202242517c746d6d5b544d4d3a3a636d705f756e69745d7c5b696e6372203a3a62715f7365715d7c246c6162656c7c2476616c756522207d0a736574203a3a62715f73657120300a70726f632070207b6669727374207b226173222022227d207b74686972642076616c75657d7d207b72657475726e2046495253547d0a62715f656d6974206f7574205b6c6973742064656661756c74735f616e645f71756f746564205b696e666f206172677320705d5d0a70726f63207020226f74686572207b6c6173742064656661756c747d22207b72657475726e205345434f4e447d0a62715f656d6974206f7574205b6c6973742071756f7465645f706172656e74205b696e666f206172677320705d5d0a70726f632070202266697273745c7832307365636f6e6422207b72657475726e2056414c55457d0a62715f656d6974206f7574205b6c69737420657363617065645f706172656e74205b696e666f206172677320705d5d0a70726f632070207b226173222076616c75652065787472617d207b72657475726e20317d0a62715f656d6974206f7574205b6c6973742071756f7465645f6d61726b6572205b696e666f206172677320705d5d0a]
    set bq_c [catch {uplevel #0 $bq_src} bq_r]
    regsub -all {[\r\n]+} $bq_r { / } bq_r
    log local0. "BQ|tmm[TMM::cmp_unit]|end|$bq_c|$bq_r"
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, TMM `RULE_INIT`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: rule load, `log local0.` lines in `/var/log/ltm`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
LOG BQ|tmm0|1|out|defaults_and_quoted {first as third}
LOG BQ|tmm0|2|out|quoted_parent {other last}
LOG BQ|tmm0|3|out|escaped_parent {first second}
LOG BQ|tmm0|4|out|quoted_marker {as value extra}
LOG BQ|tmm0|end|0|
LOG BQ|tmm1|1|out|defaults_and_quoted {first as third}
LOG BQ|tmm1|2|out|quoted_parent {other last}
LOG BQ|tmm1|3|out|escaped_parent {first second}
LOG BQ|tmm1|4|out|quoted_marker {as value extra}
LOG BQ|tmm1|end|0|
LOG BQ|tmm2|1|out|defaults_and_quoted {first as third}
LOG BQ|tmm2|2|out|quoted_parent {other last}
LOG BQ|tmm2|3|out|escaped_parent {first second}
LOG BQ|tmm2|4|out|quoted_marker {as value extra}
LOG BQ|tmm2|end|0|
LOG BQ|tmm3|1|out|defaults_and_quoted {first as third}
LOG BQ|tmm3|2|out|quoted_parent {other last}
LOG BQ|tmm3|3|out|escaped_parent {first second}
LOG BQ|tmm3|4|out|quoted_marker {as value extra}
LOG BQ|tmm3|end|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

# F5 question: ssa-empty-read-write-names: TMM `RULE_INIT`

## Question

`experiments/name-handling/f5/questions/ssa-empty-read-write-names.md`: can `set`/`incr` access the empty variable name (does the captured result equal 5); does `foreach` with a literal empty name bind the value read by `${}`; does `dict with` preserve the literal `{$name}` and the empty name; does `foreach` keep `{$name}` distinct from `name`? The SSA builder's handling of empty and literal-dollar names needs the F5 answer.

Filed under [ssa-empty-read-write-names](../bigip/questions/ssa-empty-read-write-names.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The finite source is the probe the question file named, recovered from git history; it runs unchanged except that `puts [list ...]` became the context's emitter `bq_emit out [list ...]`. In TMM the adapted source and its emitter are carried as hexadecimal and evaluated at the global level from `RULE_INIT`, because the rule loader refuses a literal `proc` inside a `when` body.

## Script

```tcl-visible
ltm rule /Common/bnc_rq {
when RULE_INIT {
    set bq_src [binary format H* 70726f632062715f656d6974207b6c6162656c2076616c75657d207b20726567737562202d616c6c207b5b5c725c6e5d2b7d202476616c7565207b202f207d2076616c75653b206c6f67206c6f63616c302e202242517c746d6d5b544d4d3a3a636d705f756e69745d7c5b696e6372203a3a62715f7365715d7c246c6162656c7c2476616c756522207d0a736574203a3a62715f73657120300a70726f632072756e207b6c6162656c20626f64797d207b0a2073657420636f6465205b6361746368205b6c6973742075706c6576656c20312024626f64795d20726573756c745d0a2062715f656d6974206f7574205b6c69737420246c6162656c2024636f64652024726573756c745d0a7d0a72756e20656d7074795f696e6372207b736574207b7d20343b20696e6372207b7d3b20736574207b7d7d0a72756e20656d7074795f666f7265616368207b666f7265616368207b7b7d7d207b56414c55457d207b73657420736176656420247b7d7d3b207365742073617665647d0a72756e20646f6c6c61725f646963745f77697468207b736574207b246e616d657d207b6b65792056414c55457d3b20646963742077697468207b246e616d657d207b73657420736176656420246b65797d3b207365742073617665647d0a72756e20656d7074795f646963745f77697468207b736574207b7d207b6b65792056414c55457d3b20646963742077697468207b7d207b73657420736176656420246b65797d3b207365742073617665647d0a72756e206c69746572616c5f646f6c6c61725f666f7265616368207b666f7265616368207b7b246e616d657d7d207b56414c55457d207b73657420736176656420247b246e616d657d7d3b207365742073617665647d0a]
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
LOG BQ|tmm0|1|out|empty_incr 0 5
LOG BQ|tmm0|2|out|empty_foreach 0 VALUE
LOG BQ|tmm0|3|out|dollar_dict_with 1 {invalid command name "dict"}
LOG BQ|tmm0|4|out|empty_dict_with 1 {invalid command name "dict"}
LOG BQ|tmm0|5|out|literal_dollar_foreach 0 VALUE
LOG BQ|tmm0|end|0|
LOG BQ|tmm1|1|out|empty_incr 0 5
LOG BQ|tmm1|2|out|empty_foreach 0 VALUE
LOG BQ|tmm1|3|out|dollar_dict_with 1 {invalid command name "dict"}
LOG BQ|tmm1|4|out|empty_dict_with 1 {invalid command name "dict"}
LOG BQ|tmm1|5|out|literal_dollar_foreach 0 VALUE
LOG BQ|tmm1|end|0|
LOG BQ|tmm2|1|out|empty_incr 0 5
LOG BQ|tmm2|2|out|empty_foreach 0 VALUE
LOG BQ|tmm2|3|out|dollar_dict_with 1 {invalid command name "dict"}
LOG BQ|tmm2|4|out|empty_dict_with 1 {invalid command name "dict"}
LOG BQ|tmm2|5|out|literal_dollar_foreach 0 VALUE
LOG BQ|tmm2|end|0|
LOG BQ|tmm3|1|out|empty_incr 0 5
LOG BQ|tmm3|2|out|empty_foreach 0 VALUE
LOG BQ|tmm3|3|out|dollar_dict_with 1 {invalid command name "dict"}
LOG BQ|tmm3|4|out|empty_dict_with 1 {invalid command name "dict"}
LOG BQ|tmm3|5|out|literal_dollar_foreach 0 VALUE
LOG BQ|tmm3|end|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

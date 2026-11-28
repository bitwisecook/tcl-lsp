# F5 question: ssa-empty-read-write-names: iApp implementation (source carried as hexadecimal)

## Question

`experiments/name-handling/f5/questions/ssa-empty-read-write-names.md`: can `set`/`incr` access the empty variable name (does the captured result equal 5); does `foreach` with a literal empty name bind the value read by `${}`; does `dict with` preserve the literal `{$name}` and the empty name; does `foreach` keep `{$name}` distinct from `name`? The SSA builder's handling of empty and literal-dollar names needs the F5 answer.

Filed under [ssa-empty-read-write-names](../bigip/questions/ssa-empty-read-write-names.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The finite source is the probe the question file named, recovered from git history; it runs unchanged except that `puts [list ...]` became the context's emitter `bq_emit out [list ...]`. Here the adapted source is carried as hexadecimal and evaluated at the global level with `uplevel #0`, because the unchanged source was refused by this context's load-time checks (see the matching file without `-hex`).

## Script

```tcl-visible
sys application template /Common/bnc_aq {
  actions { definition {
    implementation {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_7c7db52a.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
set bq_src [binary format H* 70726f632072756e207b6c6162656c20626f64797d207b0a2073657420636f6465205b6361746368205b6c6973742075706c6576656c20312024626f64795d20726573756c745d0a2062715f656d6974206f7574205b6c69737420246c6162656c2024636f64652024726573756c745d0a7d0a72756e20656d7074795f696e6372207b736574207b7d20343b20696e6372207b7d3b20736574207b7d7d0a72756e20656d7074795f666f7265616368207b666f7265616368207b7b7d7d207b56414c55457d207b73657420736176656420247b7d7d3b207365742073617665647d0a72756e20646f6c6c61725f646963745f77697468207b736574207b246e616d657d207b6b65792056414c55457d3b20646963742077697468207b246e616d657d207b73657420736176656420246b65797d3b207365742073617665647d0a72756e20656d7074795f646963745f77697468207b736574207b7d207b6b65792056414c55457d3b20646963742077697468207b7d207b73657420736176656420246b65797d3b207365742073617665647d0a72756e206c69746572616c5f646f6c6c61725f666f7265616368207b666f7265616368207b7b246e616d657d7d207b56414c55457d207b73657420736176656420247b246e616d657d7d3b207365742073617665647d0a]
set bq_c [catch {uplevel #0 $bq_src} bq_r]
bq_emit end "$bq_c|$bq_r"
    }
    presentation {

    }
  } }
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, iApp implementation

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `execute-action definition`, lines the implementation appended to a file under `/var/tmp`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
CREATE rc=0 $ tmsh -q create sys application service bnc_aq_svc template /Common/bnc_aq⟦SPACE⟧
LOG(create) BQ|iapp|out|empty_incr 0 5
LOG(create) BQ|iapp|out|empty_foreach 0 VALUE
LOG(create) BQ|iapp|out|dollar_dict_with 1 {invalid command name "dict"}
LOG(create) BQ|iapp|out|empty_dict_with 1 {invalid command name "dict"}
LOG(create) BQ|iapp|out|literal_dollar_foreach 0 VALUE
LOG(create) BQ|iapp|end|0|
RUN rc=0
LOG BQ|iapp|out|empty_incr 0 5
LOG BQ|iapp|out|empty_foreach 0 VALUE
LOG BQ|iapp|out|dollar_dict_with 1 {invalid command name "dict"}
LOG BQ|iapp|out|empty_dict_with 1 {invalid command name "dict"}
LOG BQ|iapp|out|literal_dollar_foreach 0 VALUE
LOG BQ|iapp|end|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

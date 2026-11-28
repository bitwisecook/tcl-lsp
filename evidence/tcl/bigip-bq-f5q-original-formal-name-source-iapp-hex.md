# F5 question: original-formal-name-source: iApp implementation (source carried as hexadecimal)

## Question

`experiments/name-handling/f5/questions/original-formal-name-source.md`: what exact decoded parameter names does `info args` report for each quoted, defaulted or escaped formal-list form, and does a repeated definition affect only the current command?

Filed under [original-formal-name-source](../bigip/questions/original-formal-name-source.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The finite source is the probe the question file named, recovered from git history; it runs unchanged except that `puts [list ...]` became the context's emitter `bq_emit out [list ...]`. Here the adapted source is carried as hexadecimal and evaluated at the global level with `uplevel #0`, because the unchanged source was refused by this context's load-time checks (see the matching file without `-hex`).

## Script

```tcl-visible
sys application template /Common/bnc_aq {
  actions { definition {
    implementation {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_75471404.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
set bq_src [binary format H* 70726f632070207b6669727374207b226173222022227d207b74686972642076616c75657d7d207b72657475726e2046495253547d0a62715f656d6974206f7574205b6c6973742064656661756c74735f616e645f71756f746564205b696e666f206172677320705d5d0a70726f63207020226f74686572207b6c6173742064656661756c747d22207b72657475726e205345434f4e447d0a62715f656d6974206f7574205b6c6973742071756f7465645f706172656e74205b696e666f206172677320705d5d0a70726f632070202266697273745c7832307365636f6e6422207b72657475726e2056414c55457d0a62715f656d6974206f7574205b6c69737420657363617065645f706172656e74205b696e666f206172677320705d5d0a70726f632070207b226173222076616c75652065787472617d207b72657475726e20317d0a62715f656d6974206f7574205b6c6973742071756f7465645f6d61726b6572205b696e666f206172677320705d5d0a]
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
LOG(create) BQ|iapp|out|defaults_and_quoted {first as third}
LOG(create) BQ|iapp|out|quoted_parent {other last}
LOG(create) BQ|iapp|out|escaped_parent {first second}
LOG(create) BQ|iapp|out|quoted_marker {as value extra}
LOG(create) BQ|iapp|end|0|
RUN rc=0
LOG BQ|iapp|out|defaults_and_quoted {first as third}
LOG BQ|iapp|out|quoted_parent {other last}
LOG BQ|iapp|out|escaped_parent {first second}
LOG BQ|iapp|out|quoted_marker {as value extra}
LOG BQ|iapp|end|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

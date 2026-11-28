# F5 question: frame-local-name-geometry: iApp implementation (source carried as hexadecimal)

## Question

`experiments/name-handling/f5/questions/frame-local-name-geometry.md`: does an empty procedure-local name shadow an empty global without changing it; does an unbound procedure read of `${}` ignore an existing empty global; are an empty formal, a `$name` formal and a `name` formal accepted and which local does each body read; is a relative `inner::value` name activation-local or namespace-owned? The compiler's frame-local name model needs the F5 answer.

Filed under [frame-local-name-geometry](../bigip/questions/frame-local-name-geometry.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The finite source is the probe the question file named, recovered from git history; it runs unchanged except that `puts [list ...]` became the context's emitter `bq_emit out [list ...]`. Here the adapted source is carried as hexadecimal and evaluated at the global level with `uplevel #0`, because the unchanged source was refused by this context's load-time checks (see the matching file without `-hex`).

## Script

```tcl-visible
sys application template /Common/bnc_aq {
  actions { definition {
    implementation {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_c9f3b5cc.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
set bq_src [binary format H* 70726f632072756e5f63617365207b6c6162656c20666f726d616c7320626f647920617267767d207b0a2020202073657420637265617465436f6465205b6361746368205b6c6973742070726f63206f627365727665642024666f726d616c732024626f64795d20726573756c745d0a2020202073657420696e766f6b65436f646520756e617661696c61626c650a202020206966207b24637265617465436f6465203d3d20307d207b0a202020202020202073657420696e766f6b65436f6465205b6361746368205b6c696e736572742024617267762030206f627365727665645d20726573756c745d0a202020207d0a2020202062715f656d6974206f7574205b6c69737420246c6162656c2024637265617465436f64652024696e766f6b65436f64652024726573756c745d0a202020206361746368207b72656e616d65206f62736572766564207b7d7d0a7d0a72756e5f6361736520656d7074795f626f756e64205b6c697374207b7d5d207b72657475726e20247b7d7d205b6c6973742056414c55455d0a72756e5f6361736520656d7074795f756e626f756e64207b7d207b72657475726e20247b7d7d207b7d0a72756e5f6361736520656d7074795f7772697474656e207b7d207b736574207b7d2056414c55453b2072657475726e20247b7d7d207b7d0a72756e5f6361736520646f6c6c61725f626f756e64205b6c697374207b246e616d657d5d207b72657475726e20247b246e616d657d7d205b6c6973742056414c55455d0a72756e5f6361736520646f6c6c61725f6e6f745f626f756e64205b6c697374206e616d655d207b72657475726e20247b246e616d657d7d205b6c6973742056414c55455d0a72756e5f6361736520756e6272616365645f6e616d655f6e6f745f626f756e64205b6c697374207b246e616d657d5d207b72657475726e20246e616d657d205b6c6973742056414c55455d0a72756e5f63617365207175616c69666965645f756e626f756e64207b7d207b72657475726e20247b696e6e65723a3a76616c75657d7d207b7d0a72756e5f63617365207175616c69666965645f7772697474656e207b7d207b736574207b696e6e65723a3a76616c75657d2056414c55453b2072657475726e20247b696e6e65723a3a76616c75657d7d207b7d0a736574207b7d20474c4f42414c0a72756e5f6361736520656d7074795f6c6f63616c5f736861646f77207b7d207b736574207b7d204c4f43414c3b2072657475726e20247b7d7d207b7d0a62715f656d6974206f7574205b6c69737420676c6f62616c5f656d7074795f616674657220247b7d5d0a72756e5f6361736520656d7074795f646f65735f6e6f745f696e68657269745f676c6f62616c207b7d207b72657475726e20247b7d7d207b7d0a756e736574207b7d0a]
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
LOG(create) BQ|iapp|out|empty_bound 1 unavailable {procedure "observed" has argument with no name}
LOG(create) BQ|iapp|out|empty_unbound 0 1 {can't read "": no such variable}
LOG(create) BQ|iapp|out|empty_written 0 0 VALUE
LOG(create) BQ|iapp|out|dollar_bound 0 0 VALUE
LOG(create) BQ|iapp|out|dollar_not_bound 0 1 {can't read "$name": no such variable}
LOG(create) BQ|iapp|out|unbraced_name_not_bound 0 1 {can't read "name": no such variable}
LOG(create) BQ|iapp|out|qualified_unbound 0 1 {can't read "inner::value": no such variable}
LOG(create) BQ|iapp|out|qualified_written 0 1 {can't set "inner::value": parent namespace doesn't exist}
LOG(create) BQ|iapp|out|empty_local_shadow 0 0 LOCAL
LOG(create) BQ|iapp|out|global_empty_after GLOBAL
LOG(create) BQ|iapp|out|empty_does_not_inherit_global 0 1 {can't read "": no such variable}
LOG(create) BQ|iapp|end|0|
RUN rc=0
LOG BQ|iapp|out|empty_bound 1 unavailable {procedure "observed" has argument with no name}
LOG BQ|iapp|out|empty_unbound 0 1 {can't read "": no such variable}
LOG BQ|iapp|out|empty_written 0 0 VALUE
LOG BQ|iapp|out|dollar_bound 0 0 VALUE
LOG BQ|iapp|out|dollar_not_bound 0 1 {can't read "$name": no such variable}
LOG BQ|iapp|out|unbraced_name_not_bound 0 1 {can't read "name": no such variable}
LOG BQ|iapp|out|qualified_unbound 0 1 {can't read "inner::value": no such variable}
LOG BQ|iapp|out|qualified_written 0 1 {can't set "inner::value": parent namespace doesn't exist}
LOG BQ|iapp|out|empty_local_shadow 0 0 LOCAL
LOG BQ|iapp|out|global_empty_after GLOBAL
LOG BQ|iapp|out|empty_does_not_inherit_global 0 1 {can't read "": no such variable}
LOG BQ|iapp|end|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

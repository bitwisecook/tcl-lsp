# BIGIP-NAME-051: reconciling the 2026-10-12 `namespace-captured-prefix` result

## Question

bigip-name-checks BIGIP-NAME-051 and section 6 item 5: the 2026-10-12 run `bigip-log-nh20261012exact2-tmm-RULE_INIT-10.md` (`namespace-captured-prefix`) found no `::nh::prefix` after `namespace eval ::nh {... set prefix ...}` in TMM, while the 2026-11-28 BIGIP-NAME-051 run created namespace variables as Tcl 8.4 does. Which condition explains the difference?

Filed under [namespace-eval-set-from-event](../bigip/questions/namespace-eval-set-from-event.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

The rule replays that run's operation (with `::nh` renamed `::bnq51r`) in six variants, each evaluated from a variable in `RULE_INIT` and cleaned up (namespace, `::emit`, `::prefix`) before the next; `pre=` is whether a global `prefix` existed after the variant ran. Variant `prefix-global-first` sets a global `prefix` before the operation.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when RULE_INIT {
set cl [binary format H* 6361746368207b6e616d6573706163652064656c657465203a3a626e713531727d3b206361746368207b72656e616d65203a3a656d6974207b7d7d3b206361746368207b756e736574203a3a7072656669787d]
set s [binary format H* 6e616d657370616365206576616c203a3a626e71353172207b0a2020202070726f6320656d6974207b76616c756520617267737d207b6c697374206c6f63616c202476616c75652024617267737d0a2020202073657420707265666978205b6e616d65737061636520636f6465205b6c69737420656d6974207b6120627d5d5d0a7d0a70726f6320656d6974207b617267737d207b72657475726e20676c6f62616c7d0a6576616c205b6c696e7365727420243a3a626e713531723a3a70726566697820656e64207b6320647d5d]
set c [catch {eval $s} r]; regsub -all {[\r\n]+} $r { / } r
log local0. "BNC51r|tmm[TMM::cmp_unit]|exact-eval|$c|$r|pre=[info exists ::prefix]"
uplevel #0 $cl
set s [binary format H* 6e616d657370616365206576616c203a3a626e71353172207b0a2020202070726f6320656d6974207b76616c756520617267737d207b6c697374206c6f63616c202476616c75652024617267737d0a2020202073657420707265666978205b6e616d65737061636520636f6465205b6c69737420656d6974207b6120627d5d5d0a7d0a70726f6320656d6974207b617267737d207b72657475726e20676c6f62616c7d0a6576616c205b6c696e7365727420243a3a626e713531723a3a70726566697820656e64207b6320647d5d]
set c [catch {uplevel #0 $s} r]; regsub -all {[\r\n]+} $r { / } r
log local0. "BNC51r|tmm[TMM::cmp_unit]|exact-uplevel0|$c|$r|pre=[info exists ::prefix]"
uplevel #0 $cl
set s [binary format H* 736574203a3a707265666978205052450a6e616d657370616365206576616c203a3a626e71353172207b0a2020202070726f6320656d6974207b76616c756520617267737d207b6c697374206c6f63616c202476616c75652024617267737d0a2020202073657420707265666978205b6e616d65737061636520636f6465205b6c69737420656d6974207b6120627d5d5d0a7d0a70726f6320656d6974207b617267737d207b72657475726e20676c6f62616c7d0a6576616c205b6c696e7365727420243a3a626e713531723a3a70726566697820656e64207b6320647d5d]
set c [catch {eval $s} r]; regsub -all {[\r\n]+} $r { / } r
log local0. "BNC51r|tmm[TMM::cmp_unit]|prefix-global-first|$c|$r|pre=[info exists ::prefix]"
uplevel #0 $cl
set s [binary format H* 6e616d657370616365206576616c203a3a626e71353172207b0a202020207365742070726566697820706c61696e0a7d0a736574203a3a626e713531723a3a707265666978]
set c [catch {eval $s} r]; regsub -all {[\r\n]+} $r { / } r
log local0. "BNC51r|tmm[TMM::cmp_unit]|plain-value|$c|$r|pre=[info exists ::prefix]"
uplevel #0 $cl
set s [binary format H* 6e616d657370616365206576616c203a3a626e71353172207b0a2020202070726f6320656d6974207b7d207b7d0a20202020736574207072656669782061667465722d70726f630a7d0a6c697374205b696e666f20657869737473203a3a626e713531723a3a7072656669785d205b696e666f20657869737473203a3a7072656669785d205b696e666f2076617273203a3a626e713531723a3a2a5d]
set c [catch {eval $s} r]; regsub -all {[\r\n]+} $r { / } r
log local0. "BNC51r|tmm[TMM::cmp_unit]|proc-then-set|$c|$r|pre=[info exists ::prefix]"
uplevel #0 $cl
set s [binary format H* 6e616d657370616365206576616c203a3a626e71353172207b0a2020202073657420707265666978205b6e616d65737061636520636f6465207b6c69737420787d5d0a7d0a6c697374205b696e666f20657869737473203a3a626e713531723a3a7072656669785d205b696e666f20657869737473203a3a7072656669785d205b65787072207b5b696e666f20657869737473203a3a7072656669785d203f20243a3a707265666978203a207b7d7d5d]
set c [catch {eval $s} r]; regsub -all {[\r\n]+} $r { / } r
log local0. "BNC51r|tmm[TMM::cmp_unit]|code-then-read|$c|$r|pre=[info exists ::prefix]"
uplevel #0 $cl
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
LOG tmm2[4293] BNC51r|tmm2|exact-eval|0|local {a b} {{c d}}|pre=0
LOG tmm[4293] BNC51r|tmm0|exact-eval|0|local {a b} {{c d}}|pre=0
LOG tmm[4293] BNC51r|tmm0|exact-uplevel0|0|local {a b} {{c d}}|pre=0
LOG tmm2[4293] BNC51r|tmm2|exact-uplevel0|0|local {a b} {{c d}}|pre=0
LOG tmm2[4293] BNC51r|tmm2|prefix-global-first|1|can't read "::bnq51r::prefix": no such variable|pre=1
LOG tmm[4293] BNC51r|tmm0|prefix-global-first|1|can't read "::bnq51r::prefix": no such variable|pre=1
LOG tmm[4293] BNC51r|tmm0|plain-value|0|plain|pre=0
LOG tmm2[4293] BNC51r|tmm2|plain-value|0|plain|pre=0
LOG tmm2[4293] BNC51r|tmm2|proc-then-set|0|1 0 ::bnq51r::prefix|pre=0
LOG tmm2[4293] BNC51r|tmm2|code-then-read|0|1 0 {}|pre=0
LOG tmm[4293] BNC51r|tmm0|proc-then-set|0|1 0 ::bnq51r::prefix|pre=0
LOG tmm[4293] BNC51r|tmm0|code-then-read|0|1 0 {}|pre=0
LOG tmm3[4293] BNC51r|tmm3|exact-eval|0|local {a b} {{c d}}|pre=0
LOG tmm3[4293] BNC51r|tmm3|exact-uplevel0|0|local {a b} {{c d}}|pre=0
LOG tmm3[4293] BNC51r|tmm3|prefix-global-first|1|can't read "::bnq51r::prefix": no such variable|pre=1
LOG tmm3[4293] BNC51r|tmm3|plain-value|0|plain|pre=0
LOG tmm3[4293] BNC51r|tmm3|proc-then-set|0|1 0 ::bnq51r::prefix|pre=0
LOG tmm3[4293] BNC51r|tmm3|code-then-read|0|1 0 {}|pre=0
LOG tmm1[4293] BNC51r|tmm1|exact-eval|0|local {a b} {{c d}}|pre=0
LOG tmm1[4293] BNC51r|tmm1|exact-uplevel0|0|local {a b} {{c d}}|pre=0
LOG tmm1[4293] BNC51r|tmm1|prefix-global-first|1|can't read "::bnq51r::prefix": no such variable|pre=1
LOG tmm1[4293] BNC51r|tmm1|plain-value|0|plain|pre=0
LOG tmm1[4293] BNC51r|tmm1|proc-then-set|0|1 0 ::bnq51r::prefix|pre=0
LOG tmm1[4293] BNC51r|tmm1|code-then-read|0|1 0 {}|pre=0
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

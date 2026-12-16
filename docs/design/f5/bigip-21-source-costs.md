# BIG-IP 21.1: source costs, branch percentages and cross-leg latency

These are sanitised transcripts from BIG-IP VE 21.1.0.1 build 0.0.26, captured on 2026-12-09 from 08:03 UTC. They
test whether profiler records can be attributed to source lines and branch edges of the deployed revision. They
also check whether the legacy `timing` counters measure cost, and whether event times correlate across the client
and server connection legs. The editor identity was a disposable `resource-admin` user over iControl REST. Root over
ssh captured resident bytecode as an independent lab control.

- Transcript: [`SRC-1-costs-20261209T080316Z.txt`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/SRC-1-costs-20261209T080316Z.txt)
  and the cost repeats [`SRC-1-costs-repeat-20261209T080615Z.txt`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/SRC-1-costs-repeat-20261209T080615Z.txt)
- Deployed rule and its captured resident bytecode: [`branch-rule.scf`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/SRC-1-costs-20261209T080316Z.branch-rule.scf) ·
  [`branch-rule.jsonl`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/SRC-1-costs-20261209T080316Z.branch-rule.jsonl)
- All 63,760 profiler records:
  [`branch-records.txt.xz`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/SRC-1-costs-20261209T080316Z.branch-records.txt.xz).
  The uncompressed SHA-256 is `b0e6f703762d62c216b0fce2b846f68ed01be4c45b58e937f09d5a55bcc8f666`.
- Packet metadata, REST event lines and origin times: [`latency.txt`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/SRC-1-costs-20261209T080316Z.latency.txt)
- Driver: [`source_costs.py`](../../../scripts/dev/bigip-probes/lib/fu21/source_costs.py). Loaded objects:
  [`irules/bigip-21-follow-up/SRC-1-costs/`](../../../scripts/dev/bigip-probes/irules/bigip-21-follow-up/SRC-1-costs/)

## Answer

| Question | Result |
| --- | --- |
| Deployed-revision instruction map | Verified. REST readback gave the rule at `generation` 115951 with source SHA-256 `19e636a1…b4be1`, unchanged at the end of the run. The resident capture found the handler body on all four TMMs, identical and deduplicated to one record. It holds 72 code bytes and 13 commands, and the validator passes. The transcript lists each instruction with its PC and owning source line. |
| Mapping profiler records onto that map | Verified for this rule. Records name the mnemonic only, so each request's `RP_CMD_BYTECODE` stream was replayed through the decoded code. All 1000 requests resolved to exactly one path: 1000 exact, 0 ambiguous, 0 unmatched. |
| Tcl 8.4 peephole fusion | Required for that replay. A store or `incr` followed by `pop` executes the `pop` without a record. A comparison (`lt`) followed by a conditional jump executes the jump without a record. Without these two rules no request replays. |
| Identical commands in different arms | Distinguishable. Both arms run the same `set n [string length $p]`. The `/api/` arm's trailing `jump1` and `pop` at PCs 31 and 40 separate it from the fallback arm, whose store absorbs that `pop`. |
| Branch percentages | Verified against independent tallies. The `if` site at PC 22 (`jumpFalse1`, body line 3) had 1000 evaluations: 780 fall-through into the `/api/` arm (78.0 %) and 220 taken to the fallback (22.0 %). The client sent 780 and 220, and the origin received 780 and 220. Every `/api/` request fell through and every fallback request was taken. The loop condition at PC 67 (`jumpTrue1`, line 8) had 4000 evaluations, 3000 taken and 1000 fall-through, the expected 3 + 1 per request. |
| Completeness | 50 batches of 20 requests each, stopped before the per-TMM record limit. No truncation notice appeared, and every request had its event, VM and bytecode records. |
| Legacy `timing` cost counters | Verified for unit and scaling. They count CPU cycles at the reported 3878.4 MHz clock. Loops of 0 to 2000 iterations ran in four runs, each comparing `avgCycles` with an in-rule `clock clicks` microsecond delta around the loop. The cycle slope and the clock slope agreed to ratios of 1.014, 0.997, 0.971 and 1.013. The cost per iteration itself varied between runs, from 60 to 87 ns. `avgCycles` exceeded the in-rule window by a steady 7–12 µs, the handler work outside the timed region. `totalExecutions` matched the requests sent. `minCycles` was 0 in every batch and is unusable. Single-batch `maxCycles` reached 1.06 M cycles, so a small difference between averages is within noise. |
| Per-line or per-instruction time from the profiler | Unavailable. Record timestamps are emission times, so profiler records carry counts and order but no durations ([lifecycle evidence](bigip-21-profiler-lifecycle.md)). Line costs need region timing (`timing` per event, or in-rule clocks). |
| Correlated event times across both legs | Verified with in-rule `clock clicks` read over REST. Each of the 12 requests, with a controlled 50 or 200 ms origin delay, was linked across legs: the SNAT tuple logged in `SERVER_CONNECTED` equalled the server-leg packet source, 12 of 12. The `HTTP_REQUEST_SEND`→`HTTP_RESPONSE` and `HTTP_REQUEST`→`HTTP_RESPONSE_RELEASE` intervals agreed with packets captured on each leg to within 0.55 ms (median 0.27 ms). The packet ordering bounds the appliance clock offset to 17.1796–17.1797 s (width 0.06 ms), consistent with the `ssh date` offset. |
| Clock domain | The appliance clock is free-running (NTP shows only the local clock), about 17.18 s behind the client host. Absolute end-to-end and one-way times need that offset. Offset-free BIG-IP intervals on each leg are direct. |

## Method

**Fixture.** Three probe virtuals, each SNAT automap to an origin on the client host (192.168.9.80):
- the branch rule: a two-arm `if` with the same command in each arm, plus a three-iteration `for`
- a `timing on` cost rule: a loop sized from the path, with `clock clicks` around it
- an instrumented rule logging `clock clicks`, the request ID, `TMM::cmp_unit` and both legs' tuples in nine
  client- and server-side events

The branch run used a fixed shuffle of 780 `/api/` and 220 fallback requests, each on its own connection.

**API path.** Rule readback, `reset-stats`, rule stats, the profiler lifecycle and `/var/log/ltm` reads all used
iControl REST. Profiler records went to a probe-owned high-speed-log publisher on the client host.

**Lab controls.** Resident bytecode was captured by root from `tmm.0` memory with
[`capture_tmm_irule_bytecode.py`](../../../scripts/dev/bigip-probes/lib/fu21/capture_tmm_irule_bytecode.py) and
checked with [`validate_tmm_irule_goldens.py`](../../../scripts/dev/bigip-probes/lib/fu21/validate_tmm_irule_goldens.py)
([TMM bytecode](bigip-21-tmm-bytecode.md)). Packets on both legs were captured on the client host's `eth0`, one
clock, and only their metadata is kept. Teardown removed every probe object and the temporary user, proving each
absent. The configuration was not saved.

# TS-01: per-TMM `static::` state, `after`, and a rule re-save

## Question

bigip-name-checks section 6 item 19 (TS-01), the `live::tests::worker_*` and `irule6001_*` tests: does `RULE_INIT` run once per TMM, does each TMM's `static::n` count on its own, does an `after` callback run in the TMM that scheduled it, and does re-saving the rule run `RULE_INIT` again with `n` reset?

Filed under [ts01-per-tmm-state](../bigip/questions/ts01-per-tmm-state.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

The rule is the check's text exactly. `VERSION` is `v1` for the first merge and `v2` for the re-save (a merge of the same rule with only that word changed), so the log shows which version ran. Twelve connections were opened with `curl` before and after the re-save. The rule writes the global `::g`, which demotes it from CMP; see `bigip-bq-ts01b-per-tmm-state-cmp.md` for the variant without `::g`.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when RULE_INIT { set static::n 1; log local0. "BNCts01|init|tmm=[TMM::cmp_unit]|n=$static::n|VERSION" }
when CLIENT_ACCEPTED { incr static::n; set ::g $static::n; log local0. "BNCts01|conn|tmm=[TMM::cmp_unit]|n=$static::n|g=$::g|VERSION"
    after 100 { log local0. "BNCts01|later|tmm=[TMM::cmp_unit]|n=$static::n|VERSION" } }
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
LOAD rc=0
TRAFFIC rc=0 $ for i in $(seq 1 12); do curl -s -m5 -o /dev/null -w '%{http_code} ' http://192.168.9.24:19912/c$i; done; echo
200 200 200 200 200 200 200 200 200 200 200 200⟦SPACE⟧
TRAFFIC rc=0 $ for i in $(seq 1 12); do curl -s -m5 -o /dev/null -w '%{http_code} ' http://192.168.9.24:19912/c$i; done; echo
200 200 200 200 200 200 200 200 200 200 200 200⟦SPACE⟧
LOG tmm1[3744] BNCts01|init|tmm=1|n=1|v1
LOG tmm[3744] BNCts01|init|tmm=0|n=1|v1
LOG tmm2[3744] BNCts01|init|tmm=2|n=1|v1
LOG tmm3[3744] BNCts01|init|tmm=3|n=1|v1
LOG tmm[3744] BNCts01|conn|tmm=0|n=2|g=2|v1
LOG tmm[3744] BNCts01|conn|tmm=0|n=3|g=3|v1
LOG tmm[3744] BNCts01|conn|tmm=0|n=4|g=4|v1
LOG tmm[3744] BNCts01|conn|tmm=0|n=5|g=5|v1
LOG tmm[3744] BNCts01|conn|tmm=0|n=6|g=6|v1
LOG tmm[3744] BNCts01|conn|tmm=0|n=7|g=7|v1
LOG tmm[3744] BNCts01|conn|tmm=0|n=8|g=8|v1
LOG tmm[3744] BNCts01|conn|tmm=0|n=9|g=9|v1
LOG tmm[3744] BNCts01|conn|tmm=0|n=10|g=10|v1
LOG tmm[3744] BNCts01|conn|tmm=0|n=11|g=11|v1
LOG tmm[3744] BNCts01|conn|tmm=0|n=12|g=12|v1
LOG tmm[3744] BNCts01|conn|tmm=0|n=13|g=13|v1
LOG tmm1[3744] BNCts01|init|tmm=1|n=1|v2
LOG tmm2[3744] BNCts01|init|tmm=2|n=1|v2
LOG tmm[3744] BNCts01|init|tmm=0|n=1|v2
LOG tmm3[3744] BNCts01|init|tmm=3|n=1|v2
LOG tmm[3744] BNCts01|conn|tmm=0|n=2|g=2|v2
LOG tmm[3744] BNCts01|conn|tmm=0|n=3|g=3|v2
LOG tmm[3744] BNCts01|conn|tmm=0|n=4|g=4|v2
LOG tmm[3744] BNCts01|conn|tmm=0|n=5|g=5|v2
LOG tmm[3744] BNCts01|conn|tmm=0|n=6|g=6|v2
LOG tmm[3744] BNCts01|conn|tmm=0|n=7|g=7|v2
LOG tmm[3744] BNCts01|conn|tmm=0|n=8|g=8|v2
LOG tmm[3744] BNCts01|conn|tmm=0|n=9|g=9|v2
LOG tmm[3744] BNCts01|conn|tmm=0|n=10|g=10|v2
LOG tmm[3744] BNCts01|conn|tmm=0|n=11|g=11|v2
LOG tmm[3744] BNCts01|conn|tmm=0|n=12|g=12|v2
LOG tmm[3744] BNCts01|conn|tmm=0|n=13|g=13|v2
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

# BIGIP-NAME-071: What runs after a response, a drop or a DNS answer, and payload without collect (rule 1)

## Question

After `HTTP::respond` in `HTTP_REQUEST`, does a later `HTTP::header insert` or a second `HTTP::respond`/`HTTP::redirect` raise or log an error, and do the commands after `drop` or `DNS::return` in the same event still run? Does `HTTP::payload` return data in `HTTP_REQUEST` with no `HTTP::collect`?

The iRules flow checks claim each of these: IRULE1201 (header change after a response), IRULE1202 (a second response), IRULE5002 (commands after `drop` still run, so the drop needs a `return`), IRULE5004 (the same after `DNS::return`), IRULE1005/IRULE1006 (payload needs a collect). The checks are `rust/tcl-compiler/src/irules_checks/`; the examples are in `docs/design/compiler/value-transfers-examples.md`. The test-scrub ledger (`docs/work/test-scrub/ledger/taint.tsv`, cause `irules-checks-dialect-blind-unit`) keeps those tests on this check. None is measured.

Filed under [bigip-name-071](../bigip/questions/bigip-name-071.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below (the check's rule text as printed, wrapped in `ltm rule` where it was a bare `when` block) was merged after its names were proved absent; a virtual server `/Common/bnc_vs` on 192.168.9.24:19912 (`tcp` and `http`, or `udp` and `dns` for a `DNS_REQUEST` rule; pool `/Common/bnc_pool` where the rule does not answer itself) attached the rule and the traffic shown was sent. Everything was deleted and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_r71a {
when HTTP_REQUEST {
    set bnc_id BIGIP-NAME-071
    log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|payload|[string length [HTTP::payload]]"
    HTTP::respond 200 content "BNC $bnc_id" Connection close
    set bnc_rc [catch {HTTP::header insert X-Bnc71 yes} bnc_r]
    log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|after_respond_header|$bnc_rc|$bnc_r"
    set bnc_rc [catch {HTTP::respond 200 content again} bnc_r]
    log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|second_respond|$bnc_rc|$bnc_r"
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
VIRTUAL rc=0
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' -H 'Host: bnc.example' http://192.168.9.24:19912/x
BNC BIGIP-NAME-071 HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' --data-binary 0123456789 http://192.168.9.24:19912/post
BNC BIGIP-NAME-071 HTTP=200
LOG BNC|BIGIP-NAME-071|tmm2|after_respond_header|1|Can't call after responding - ERR_NOT_SUPPORTED (line 1)     invoked from within "HTTP::header insert X-Bnc71 yes"
LOG BNC|BIGIP-NAME-071|tmm2|payload|0
LOG BNC|BIGIP-NAME-071|tmm2|payload|10
LOG BNC|BIGIP-NAME-071|tmm2|second_respond|1|Operation not supported. Multiple redirect/respond invocations not allowed (line 1)     invoked from within "HTTP::respond 200 content again"
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

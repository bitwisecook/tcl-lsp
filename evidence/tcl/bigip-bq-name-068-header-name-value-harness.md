# BIGIP-NAME-068: `HTTP::header NAME VALUE`, scripts held in variables

## Question

bigip-name-checks BIGIP-NAME-068 and section 6 item 9: does TMM accept `HTTP::header NAME VALUE` (first word a header name, not a subcommand), and as what: a read, an insert, or an error? Is it refused at load or at run time, and does it raise after `HTTP::respond`? `irules_checks::tests::irule1201_http_after_respond_fires` waits on this; the registry describes no such form.

Filed under [http-header-name-value-form](../bigip/questions/http-header-name-value-form.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap, no pool then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST {
    set bnc_id BIGIP-NAME-068
    set bnc_obs {
        bare    {HTTP::header Host}
        pair    {HTTP::header X-Bnc one}
        seen    {HTTP::header exists X-Bnc}
        insert  {HTTP::header insert X-Bnc2 two}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    HTTP::respond 200 content "BNC $bnc_id [TMM::cmp_unit]" Connection close
    set bnc_obs {
        after_pair   {HTTP::header X-Bnc3 three}
        after_insert {HTTP::header insert X-Bnc4 four}
        after_read   {HTTP::header value Host}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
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
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/x
BNC BIGIP-NAME-068 2 HTTP=200
LOG tmm2[3744] BNC|BIGIP-NAME-068|tmm2|bare|0|192.168.9.24:19912
LOG tmm2[3744] BNC|BIGIP-NAME-068|tmm2|pair|0|
LOG tmm2[3744] BNC|BIGIP-NAME-068|tmm2|seen|0|1
LOG tmm2[3744] BNC|BIGIP-NAME-068|tmm2|insert|0|
LOG tmm2[3744] BNC|BIGIP-NAME-068|tmm2|after_pair|1|Can't call after responding - ERR_NOT_SUPPORTED (line 1) /     invoked from within / "HTTP::header X-Bnc3 three" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s"
LOG tmm2[3744] BNC|BIGIP-NAME-068|tmm2|after_insert|1|Can't call after responding - ERR_NOT_SUPPORTED (line 1) /     invoked from within / "HTTP::header insert X-Bnc4 four" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s"
LOG tmm2[3744] BNC|BIGIP-NAME-068|tmm2|after_read|1|Can't call after responding - ERR_NOT_SUPPORTED (line 1) /     invoked from within / "HTTP::header value Host" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s"
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

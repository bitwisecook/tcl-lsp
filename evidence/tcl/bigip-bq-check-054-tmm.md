# BIGIP-NAME-054: Protocol commands from other namespaces and procs; user shadowing

## Question

Is `HTTP::method` reachable from a user namespace and from a proc, does a user proc `::ns::HTTP::method` shadow it from inside `::ns`, and does the absolute name bypass the shadow?

If protocol commands follow ordinary relative-qualified lookup, the resolver must apply `command_resolution_candidates` to them too, and a same-named user namespace changes the target.

Filed under [bigip-name-054](../bigip/questions/bigip-name-054.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below (the check's rule text as printed, wrapped in `ltm rule` where it was a bare `when` block) was merged after its names were proved absent; a virtual server `/Common/bnc_vs` on 192.168.9.24:19912 (`tcp` and `http`, or `udp` and `dns` for a `DNS_REQUEST` rule; pool `/Common/bnc_pool` where the rule does not answer itself) attached the rule and the traffic shown was sent. Everything was deleted and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_r54 {
when HTTP_REQUEST {
    set bnc_id BIGIP-NAME-054
    set bnc_obs {
        plain  {HTTP::method}
        abs    {::HTTP::method}
        inns   {namespace eval ::bnq54 {HTTP::method}}
        inproc {proc ::bnq54::bnq54p {} {HTTP::method}; ::bnq54::bnq54p}
        shadow {namespace eval ::bnq54::HTTP {}; proc ::bnq54::HTTP::method {} {return SHADOW}; namespace eval ::bnq54 {HTTP::method}}
        absns  {namespace eval ::bnq54 {::HTTP::method}}
    }
    set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
    catch {uplevel #0 $bnc_w}
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
    HTTP::respond 200 content "BNC $bnc_id [TMM::cmp_unit]" Connection close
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
BNC BIGIP-NAME-054 2 HTTP=200
LOG BNC|BIGIP-NAME-054|tmm2|absns|0|GET
LOG BNC|BIGIP-NAME-054|tmm2|abs|0|GET
LOG BNC|BIGIP-NAME-054|tmm2|inns|0|GET
LOG BNC|BIGIP-NAME-054|tmm2|inproc|0|GET
LOG BNC|BIGIP-NAME-054|tmm2|plain|0|GET
LOG BNC|BIGIP-NAME-054|tmm2|shadow|0|SHADOW
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.

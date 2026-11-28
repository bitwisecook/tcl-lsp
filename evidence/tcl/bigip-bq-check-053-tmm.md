# BIGIP-NAME-053: Are protocol commands real namespaced commands? (TMM `RULE_INIT`)

## Question

Do `HTTP::header`, `IP::client_addr`, `TMM::cmp_unit` live in Tcl namespaces `::HTTP`, `::IP`, `::TMM`, and are they visible to `namespace which`, `info commands` and `namespace origin`?

`docs/design/contracts/namespace-model.md` §2 and `ProtocolNamespaceSpec` (`rust/tcl-registry/src/profiles.rs`) treat `HTTP::` and friends as command prefixes, not Tcl namespaces. A user namespace that shadows them, and `::HTTP::method` working, suggest real namespaces.

Filed under [bigip-name-053](../bigip/questions/bigip-name-053.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r53 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-053
    set bnc_obs {
        nsex   {list [namespace exists ::HTTP] [namespace exists ::IP] [namespace exists ::TCP] [namespace exists ::TMM]}
        which  {list [namespace which -command HTTP::header] [namespace which -command ::HTTP::header] [namespace which -command IP::client_addr] [namespace which -command TMM::cmp_unit]}
        count  {list [llength [info commands]] [llength [info commands HTTP::*]] [llength [info commands ::HTTP::*]] [llength [info procs ::HTTP::*]]}
        names  {lrange [lsort [info commands ::HTTP::*]] 0 7}
        origin {list [catch {namespace origin HTTP::header} m] $m}
        fromns {namespace eval ::bnq53 {namespace which -command HTTP::header}}
    }
    set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
    catch {uplevel #0 $bnc_w}
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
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
LOG BNC|BIGIP-NAME-053|tmm0|count|0|152 31 31 0
LOG BNC|BIGIP-NAME-053|tmm0|fromns|0|::HTTP::header
LOG BNC|BIGIP-NAME-053|tmm0|names|0|::HTTP::close ::HTTP::collect ::HTTP::cookie ::HTTP::disable ::HTTP::enable ::HTTP::fallback ::HTTP::has_responded ::HTTP::header
LOG BNC|BIGIP-NAME-053|tmm0|nsex|0|1 1 1 1
LOG BNC|BIGIP-NAME-053|tmm0|origin|0|0 ::HTTP::header
LOG BNC|BIGIP-NAME-053|tmm0|which|0|::HTTP::header ::HTTP::header ::IP::client_addr ::TMM::cmp_unit
LOG BNC|BIGIP-NAME-053|tmm1|count|0|152 31 31 0
LOG BNC|BIGIP-NAME-053|tmm1|fromns|0|::HTTP::header
LOG BNC|BIGIP-NAME-053|tmm1|names|0|::HTTP::close ::HTTP::collect ::HTTP::cookie ::HTTP::disable ::HTTP::enable ::HTTP::fallback ::HTTP::has_responded ::HTTP::header
LOG BNC|BIGIP-NAME-053|tmm1|nsex|0|1 1 1 1
LOG BNC|BIGIP-NAME-053|tmm1|origin|0|0 ::HTTP::header
LOG BNC|BIGIP-NAME-053|tmm1|which|0|::HTTP::header ::HTTP::header ::IP::client_addr ::TMM::cmp_unit
LOG BNC|BIGIP-NAME-053|tmm2|count|0|152 31 31 0
LOG BNC|BIGIP-NAME-053|tmm2|fromns|0|::HTTP::header
LOG BNC|BIGIP-NAME-053|tmm2|names|0|::HTTP::close ::HTTP::collect ::HTTP::cookie ::HTTP::disable ::HTTP::enable ::HTTP::fallback ::HTTP::has_responded ::HTTP::header
LOG BNC|BIGIP-NAME-053|tmm2|nsex|0|1 1 1 1
LOG BNC|BIGIP-NAME-053|tmm2|origin|0|0 ::HTTP::header
LOG BNC|BIGIP-NAME-053|tmm2|which|0|::HTTP::header ::HTTP::header ::IP::client_addr ::TMM::cmp_unit
LOG BNC|BIGIP-NAME-053|tmm3|count|0|152 31 31 0
LOG BNC|BIGIP-NAME-053|tmm3|fromns|0|::HTTP::header
LOG BNC|BIGIP-NAME-053|tmm3|names|0|::HTTP::close ::HTTP::collect ::HTTP::cookie ::HTTP::disable ::HTTP::enable ::HTTP::fallback ::HTTP::has_responded ::HTTP::header
LOG BNC|BIGIP-NAME-053|tmm3|nsex|0|1 1 1 1
LOG BNC|BIGIP-NAME-053|tmm3|origin|0|0 ::HTTP::header
LOG BNC|BIGIP-NAME-053|tmm3|which|0|::HTTP::header ::HTTP::header ::IP::client_addr ::TMM::cmp_unit
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

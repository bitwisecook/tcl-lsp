# BIGIP-NAME-053: Are protocol commands real namespaced commands? (on-box `tclsh8.4`)

## Question

Do `HTTP::header`, `IP::client_addr`, `TMM::cmp_unit` live in Tcl namespaces `::HTTP`, `::IP`, `::TMM`, and are they visible to `namespace which`, `info commands` and `namespace origin`?

`docs/design/contracts/namespace-model.md` §2 and `ProtocolNamespaceSpec` (`rust/tcl-registry/src/profiles.rs`) treat `HTTP::` and friends as command prefixes, not Tcl namespaces. A user namespace that shadows them, and `::HTTP::method` working, suggest real namespaces.

Filed under [bigip-name-053](../bigip/questions/bigip-name-053.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the on-box `tclsh8.4` context. The script below was copied to the appliance and run.

The section 2.5 control: the same `bnc_obs` through `/usr/bin/tclsh8.4` (8.4.13) on the appliance.

## Script

```tcl-visible
set bnc_id BIGIP-NAME-053
set bnc_obs {
        nsex   {list [namespace exists ::HTTP] [namespace exists ::IP] [namespace exists ::TCP] [namespace exists ::TMM]}
        which  {list [namespace which -command HTTP::header] [namespace which -command ::HTTP::header] [namespace which -command IP::client_addr] [namespace which -command TMM::cmp_unit]}
        count  {list [llength [info commands]] [llength [info commands HTTP::*]] [llength [info commands ::HTTP::*]] [llength [info procs ::HTTP::*]]}
        names  {lrange [lsort [info commands ::HTTP::*]] 0 7}
        origin {list [catch {namespace origin HTTP::header} m] $m}
        fromns {namespace eval ::bnq53 {namespace which -command HTTP::header}}
}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    puts "BNC|$bnc_id|tclsh|$bnc_l|$bnc_rc|$bnc_r"
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, on-box `tclsh8.4`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: process standard output
- Exit status: decoded below
- Standard output: decoded below
- Standard error: Not recorded
- Recorded result:

```text-visible
RUN rc=0
OUT BNC|BIGIP-NAME-053|tclsh|nsex|0|0 0 0 0
OUT BNC|BIGIP-NAME-053|tclsh|which|0|{} {} {} {}
OUT BNC|BIGIP-NAME-053|tclsh|count|0|85 0 0 0
OUT BNC|BIGIP-NAME-053|tclsh|names|0|
OUT BNC|BIGIP-NAME-053|tclsh|origin|0|1 {invalid command name "HTTP::header"}
OUT BNC|BIGIP-NAME-053|tclsh|fromns|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

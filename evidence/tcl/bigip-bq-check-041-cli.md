# BIGIP-NAME-041: `proc` with a relative name inside `namespace eval` (tmsh `cli script`)

## Question

Is a relative `proc` name created in the namespace the `namespace eval` entered?

This is the definition-site rule every consumer uses to qualify a proc (`NativeNameProtocol::command_publication_input`). It is already known to differ in the tmsh-hosted contexts, which `BigIpExecutionContext` does not yet express.

Filed under [bigip-name-041](../bigip/questions/bigip-name-041.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the work order's section 2.2 `cli script` wrapper (mode as in the check), executed with `tmsh run cli script`.

## Script

```tcl-visible
cli script /Common/bnc_c41 {
proc script::run {} {
    set bnc_id BIGIP-NAME-041
    set bnc_obs {
        def    {namespace eval ::bnq41 {proc bnq41p {} {return [namespace current]}}; list}
        where  {list [namespace which -command ::bnq41::bnq41p] [namespace which -command ::bnq41p]}
        call   {list [catch {::bnq41::bnq41p} a] $a [catch {::bnq41p} b] $b}
        qualin {namespace eval ::bnq41 {namespace eval bnq41sub {}; proc bnq41sub::bnq41q {} {return Q}}; list [namespace which -command ::bnq41::bnq41sub::bnq41q] [namespace which -command ::bnq41sub::bnq41q] [namespace which -command ::bnq41q]}
        absin  {namespace eval ::bnq41 {proc ::bnq41r {} {return [namespace current]}}; ::bnq41r}
    }
    set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
    catch {uplevel #0 $bnc_w}
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        puts "BNC|$bnc_id|cli|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, tmsh `cli script`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `tmsh run cli script`, standard output
- Exit status: decoded below
- Standard output: decoded below
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
RUN rc=0
OUT BNC|BIGIP-NAME-041|cli|def|0|
OUT BNC|BIGIP-NAME-041|cli|where|0|{} ::bnq41p
OUT BNC|BIGIP-NAME-041|cli|call|0|1 {invalid command name "::bnq41::bnq41p"} 0 ::
OUT BNC|BIGIP-NAME-041|cli|qualin|1|can't create procedure "bnq41sub::bnq41q": unknown namespace
OUT BNC|BIGIP-NAME-041|cli|absin|0|::
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

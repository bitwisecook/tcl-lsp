# nativeproc1 `tcltest-shared-lifecycle` (iApp implementation, native `proc` restored)

## Question

`f5-pattern-tcltest-shared-lifecycle` (`naming.corpus-pattern.tcltest-shared-lifecycle`): What lookup completion and result does the exact tcltest-shared-lifecycle reduction produce after successful setup on each recorded provider?

**Condition: not the F5 environment as shipped.** Before the case, a prelude replaces scriptd's `proc` wrapper with the native command it wraps (`rename ::proc ::bnc6_f5_proc; rename ::_proc ::proc`), and a postlude puts the wrapper back afterwards. Without the prelude `package require tcltest` does not load in this context (runs `nh20261012exact1`), because the wrapper defines every bare `proc` inside `namespace eval tcltest` in `::` (see [the wrapper probe](bigip-bq-nativeproc-wrapper-cli.md)). So this run answers what the program does in this context's interpreter once the native `proc` is restored, not what it does in F5 code as shipped.

Filed under [corpus-f5-rule-procedures](../bigip/questions/corpus-f5-rule-procedures.md).

## Assumptions

Run on 2026-12-07 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

Harness: run `nativeproc1`. The setup, operation and cleanup scripts are byte-for-byte those of run `nh20261012exact1` for this case (`scripts/dev/bigip-probes/name-patterns/cases.py`, `hosted_cases()`): an ownership guard proving the program's own names absent, `package require tcltest` and `::tcltest::configure -match <case>` (Wiki cases), the complete unchanged original source as the operation, and a cleanup that deletes only names proved absent and restores the tcltest selection. Two stages are added: `redirect` points tcltest's output and error channels at files under `/var/tmp` (`bnc6_np_*`), and `report` puts them back to `stdout`/`stderr`, reads the files, deletes them and emits their contents as `tcltest-out`/`tcltest-err`. The operation runs only after a successful setup, as in `exact1`. The `prelude`/`postlude` stages are described above. A Wiki pass or failure is the real tcltest verdict for the selected test only (`-result` compared by tcltest); a constraint skip is not a result. For `tcltest-shared-lifecycle` the operation's return value is the result; tcltest is loaded by the source itself, so the `redirect` stage fails before it and its output stays on `stdout`.

## Script

```tcl-visible
sys application template /Common/bnc6_np_a {
  actions { definition {
    implementation {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_55435208.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
set nh_out /var/tmp/bnc6_np_iapp_tcltest-shared-lifecycle.out
set nh_err /var/tmp/bnc6_np_iapp_tcltest-shared-lifecycle.out.err
set nh_prelude {if {![llength [info commands ::_proc]]} {error {no ::_proc in this interpreter}}
rename ::proc ::bnc6_f5_proc
rename ::_proc ::proc
list [info commands ::proc] [llength [info procs ::proc]] [info commands ::bnc6_f5_proc]
}
set nh_setup {set nh_guard_scope [namespace current]
set nh_guard_procs {}
set nh_guard_absent {}
foreach nh_guard_name {::nh} {
    if {[namespace exists $nh_guard_name] || [llength [info commands $nh_guard_name]]} {error [list ownership-collision namespace-or-command $nh_guard_name]}
    lappend nh_guard_absent [list namespace-and-command $nh_guard_name]
}
foreach nh_guard_tail {} {
    set nh_guard_name [string trimright $nh_guard_scope :]::$nh_guard_tail
    if {[llength [info commands $nh_guard_name]] || [string length [namespace which -command $nh_guard_tail]]} {error [list ownership-collision procedure $nh_guard_name resolved [namespace which -command $nh_guard_tail]]}
    lappend nh_guard_procs $nh_guard_name
    lappend nh_guard_absent [list procedure $nh_guard_name fallback $nh_guard_tail]
}
foreach nh_guard_name {} {
    if {[namespace exists $nh_guard_name] || [llength [info commands $nh_guard_name]]} {error [list ownership-collision command-or-namespace $nh_guard_name]}
    lappend nh_guard_procs $nh_guard_name
    lappend nh_guard_absent [list command-and-namespace $nh_guard_name]
}
foreach nh_guard_name {} {
    if {[info exists $nh_guard_name] || [llength [info vars $nh_guard_name]] || [llength [trace vinfo $nh_guard_name]]} {error [list ownership-collision frame-variable $nh_guard_name]}
    lappend nh_guard_absent [list frame-variable $nh_guard_name]
}
if {[string length [package provide tcltest]] && [llength [info commands ::tcltest::configure]]} {
    if {[::tcltest::configure -match] != "*" || [llength [::tcltest::configure -skip]]} {error {ownership-collision pre-existing tcltest selection}}
}
list ownership-guard execution-namespace $nh_guard_scope absent $nh_guard_absent
}
set nh_redirect {::tcltest::configure -outfile $nh_out -errfile $nh_err
list [::tcltest::outputChannel] [::tcltest::errorChannel]
}
set nh_operation {package require tcltest
namespace eval ::nh {
    namespace import ::tcltest::*
    set observed {}
    test name-corpus-1 {} -setup {
        set payload {a b}
    } -body {
        lappend observed [set payload]
    } -cleanup {
        lappend observed [set payload]
        unset payload
    } -result {{a b}}
}
list $::nh::observed [info exists ::nh::payload]

}
set nh_report {if {[llength [info commands ::tcltest::configure]]} {catch {::tcltest::configure -outfile stdout -errfile stderr}}
set nh_rep {}
foreach nh_f [list $nh_out $nh_err] {
    if {[file exists $nh_f]} {set nh_h [open $nh_f]; lappend nh_rep [read $nh_h]; close $nh_h; file delete $nh_f} else {lappend nh_rep absent}
}
set nh_rep
}
set nh_cleanup {if {$nh_setup_code == 0} {
    foreach nh_guard_name $nh_guard_procs {
        if {[llength [info commands $nh_guard_name]]} {rename $nh_guard_name {}}
    }
    foreach nh_guard_name {::nh} {
        if {[namespace exists $nh_guard_name]} {namespace delete $nh_guard_name}
    }
    foreach nh_guard_name {} {unset -nocomplain $nh_guard_name}
    set nh_guard_remaining {}
    foreach nh_guard_name $nh_guard_procs {
        if {[llength [info commands $nh_guard_name]]} {lappend nh_guard_remaining [list command $nh_guard_name]}
    }
    foreach nh_guard_name {::nh} {
        if {[namespace exists $nh_guard_name]} {lappend nh_guard_remaining [list namespace $nh_guard_name]}
    }
    foreach nh_guard_name {} {
        if {[info exists $nh_guard_name]} {lappend nh_guard_remaining [list frame-variable $nh_guard_name]}
    }
    list ownership-cleanup execution-namespace $nh_guard_scope remaining $nh_guard_remaining
} else {
    list ownership-not-acquired original-source-unreached
}
}
set nh_postlude {rename ::proc ::_proc
rename ::bnc6_f5_proc ::proc
list [llength [info procs ::proc]] [llength [info commands ::_proc]] [info commands ::bnc6_f5_proc]
}
set nh_prelude_code 0
set nh_setup_code -1
set nh_prelude_code [catch {eval $nh_prelude} nh_r]
bq_emit prelude "$nh_prelude_code|$nh_r"
if {$nh_prelude_code == 0} {
    set nh_setup_code [catch {eval $nh_setup} nh_r]
    bq_emit setup "$nh_setup_code|$nh_r"
    if {$nh_setup_code == 1} {bq_emit setup-errorinfo "$::errorInfo"}
    if {$nh_setup_code == 0} {
        set nh_c [catch {eval $nh_redirect} nh_r]
        bq_emit redirect "$nh_c|$nh_r"
        set nh_c [catch {eval $nh_operation} nh_r]
        bq_emit operation "$nh_c|$nh_r"
        if {$nh_c == 1} {bq_emit operation-errorinfo "$::errorInfo"}
    }
    set nh_c [catch {eval $nh_report} nh_r]
    if {$nh_c} {bq_emit report "$nh_c|$nh_r"} else {
        bq_emit tcltest-out "[lindex $nh_r 0]"
        bq_emit tcltest-err "[lindex $nh_r 1]"
    }
    if {$nh_setup_code != -1} {
        set nh_c [catch {eval $nh_cleanup} nh_r]
        bq_emit cleanup "$nh_c|$nh_r"
    }
    set nh_c [catch {eval $nh_postlude} nh_r]
    bq_emit postlude "$nh_c|$nh_r"
}
bq_emit done 1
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
CREATE rc=0 $ tmsh -q create sys application service bnc6_np_a_svc template /Common/bnc6_np_a⟦SPACE⟧
LOG(create) BQ|iapp|prelude|0|::proc 0 ::bnc6_f5_proc
LOG(create) BQ|iapp|setup|0|ownership-guard execution-namespace :: absent {{namespace-and-command ::nh}}
LOG(create) BQ|iapp|redirect|1|invalid command name "::tcltest::configure"
LOG(create) BQ|iapp|operation|0|{{a b} {a b}} 0
LOG(create) BQ|iapp|tcltest-out|absent
LOG(create) BQ|iapp|tcltest-err|absent
LOG(create) BQ|iapp|cleanup|0|ownership-cleanup execution-namespace :: remaining {}
LOG(create) BQ|iapp|postlude|0|1 1 {}
LOG(create) BQ|iapp|done|1
RUN rc=0
LOG BQ|iapp|prelude|0|::proc 0 ::bnc6_f5_proc
LOG BQ|iapp|setup|0|ownership-guard execution-namespace :: absent {{namespace-and-command ::nh}}
LOG BQ|iapp|redirect|1|invalid command name "::tcltest::configure"
LOG BQ|iapp|operation|0|{{a b} {a b}} 0
LOG BQ|iapp|tcltest-out|absent
LOG BQ|iapp|tcltest-err|absent
LOG BQ|iapp|cleanup|0|ownership-cleanup execution-namespace :: remaining {}
LOG BQ|iapp|postlude|0|1 1 {}
LOG BQ|iapp|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

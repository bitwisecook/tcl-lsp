# nativeproc1 `wiki-code-7` (iApp implementation, native `proc` restored)

## Question

`f5-pattern-wiki-code-7` (`naming.wiki.code-6`): Do the original nested namespace-code command heads invoke their scoped target through the default unknown handler on each recorded C release?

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
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_4a29d8eb.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
set nh_out /var/tmp/bnc6_np_iapp_wiki-code-7.out
set nh_err /var/tmp/bnc6_np_iapp_wiki-code-7.out.err
set nh_prelude {if {![llength [info commands ::_proc]]} {error {no ::_proc in this interpreter}}
rename ::proc ::bnc6_f5_proc
rename ::_proc ::proc
list [info commands ::proc] [llength [info procs ::proc]] [info commands ::bnc6_f5_proc]
}
set nh_setup {set nh_guard_scope [namespace current]
set nh_guard_procs {}
set nh_guard_absent {}
foreach nh_guard_name {} {
    if {[namespace exists $nh_guard_name] || [llength [info commands $nh_guard_name]]} {error [list ownership-collision namespace-or-command $nh_guard_name]}
    lappend nh_guard_absent [list namespace-and-command $nh_guard_name]
}
foreach nh_guard_tail {isolated} {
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
package require tcltest
set nh_guard_tcltest_match [::tcltest::configure -match]
set nh_guard_tcltest_skip [::tcltest::configure -skip]
set nh_guard_tcltest_verbose [::tcltest::configure -verbose]
::tcltest::configure -match wiki-code-7 -skip {}
list ownership-guard execution-namespace $nh_guard_scope absent $nh_guard_absent selected wiki-code-7 tcltest [package present tcltest]
}
set nh_redirect {::tcltest::configure -outfile $nh_out -errfile $nh_err
list [::tcltest::outputChannel] [::tcltest::errorChannel]
}
set nh_operation {# SPDX-License-Identifier: AGPL-3.0-or-later

package require tcltest
::tcltest::configure -verbose {pass body error skip}
::tcltest::testConstraint tcl85 [expr {[package vcompare [info patchlevel] 8.5] >= 0}]
::tcltest::testConstraint tcloo [expr {[llength [info commands ::oo::class]] != 0}]
::tcltest::testConstraint aunt [expr {[package vcompare [info patchlevel] 8.6] < 0}]
::tcltest::testConstraint noAunt [expr {[package vcompare [info patchlevel] 8.6] >= 0}]

proc isolated {script} {
    set child [interp create]
    set code [catch {interp eval $child $script} result]
    interp delete $child
    if {$code != 0} {return -code $code $result}
    return $result
}

puts [list oracle [info patchlevel] library [info library] tcltest [package present tcltest]]

::tcltest::test wiki-prefix-1 {list prefix preserves embedded data} -body {
    isolated {
        proc take {fixed value} {list $fixed $value}
        set prefix [list take {x; error injected}]
        eval [linsert $prefix end {a b}]
    }
} -result {{x; error injected} {a b}}

::tcltest::test wiki-prefix-2 {script and list prefix treat newline differently} -constraints tcl85 -body {
    isolated {
        proc take args {return $args}
        proc extra {} {return script}
        set prefix "take\nextra"
        list [{*}$prefix] [eval $prefix]
    }
} -result {extra script}

::tcltest::test wiki-prefix-3 {builder spelling alone cannot prove list construction} -body {
    isolated {
        namespace eval n {
            proc list args {return {other}}
            proc take args {return intended}
            proc other args {return actual}
            eval [list take {a b}]
        }
    }
} -result actual

::tcltest::test wiki-code-1 {namespace code captures command lookup namespace} -body {
    isolated {
        proc take args {return global}
        namespace eval n {
            proc take args {return [linsert $args 0 local]}
            set ::prefix [namespace code [list take fixed]]
        }
        eval [linsert $prefix end {a b}]
    }
} -result {local fixed {a b}}

::tcltest::test wiki-code-2 {captured namespace does not capture a proc local} -body {
    isolated {
        namespace eval n {
            variable x namespace
            proc build {} {set x local; namespace code {set x}}
        }
        eval [n::build]
    }
} -result namespace

::tcltest::test wiki-code-3 {captured command spelling observes replacement} -body {
    isolated {
        namespace eval n {proc take {} {return old}; set ::prefix [namespace code take]}
        rename n::take n::saved
        proc n::take {} {return replacement}
        eval $prefix
    }
} -result replacement

::tcltest::test wiki-code-4 {inscope requires a live namespace} -body {
    isolated {
        namespace eval n {set ::prefix [namespace code {set x}]}
        namespace delete n
        catch {eval $prefix}
    }
} -result 1

::tcltest::test wiki-code-5 {namespace name may denote a recreated namespace} -body {
    isolated {
        namespace eval n {set x old; set ::prefix [namespace code {set x}]}
        namespace delete n
        namespace eval n {set x recreated}
        eval $prefix
    }
} -result recreated

::tcltest::test wiki-code-6 {legacy unknown repairs nested namespace code} -constraints aunt -body {
    isolated {
        namespace eval n {proc take x {return $x}; set ::prefix [list [namespace code take] fixed]}
        eval $prefix
    }
} -result fixed

::tcltest::test wiki-code-7 {modern unknown rejects nested namespace code} -constraints noAunt -body {
    isolated {
        namespace eval n {proc take x {return $x}; set ::prefix [list [namespace code take] fixed]}
        catch {eval $prefix}
    }
} -result 1

::tcltest::test wiki-factory-1 {finite factory substitutes constant body data} -body {
    isolated {
        namespace eval n {
            foreach name {alpha beta} {proc $name {} [list return $name]}
        }
        list [n::alpha] [n::beta]
    }
} -result {alpha beta}

::tcltest::test wiki-factory-2 {braced factory body does not capture loop local} -body {
    isolated {
        proc build {} {
            foreach name {alpha beta} {proc ::$name {} {return $name}}
        }
        build
        catch {alpha}
    }
} -result 1

::tcltest::test wiki-alias-1 {alias target name rebinds while import retains command} -body {
    isolated {
        namespace eval n {namespace export take; proc take x {list old $x}}
        namespace eval consumer {namespace import ::n::take}
        interp alias {} alias {} n::take fixed
        rename n::take n::saved
        proc n::take x {list replacement $x}
        list [alias] [consumer::take fixed]
    }
} -result {{replacement fixed} {old fixed}}

::tcltest::test wiki-alias-2 {alias target interpreter owns lookup} -body {
    isolated {
        proc take {} {return main}
        interp create helper
        interp eval helper {proc take {} {return helper}}
        interp alias {} alias helper take
        alias
    }
} -result helper

::tcltest::test wiki-rename-1 {renaming a proc changes its namespace context} -body {
    isolated {
        namespace eval one {variable x one; proc take {} {variable x; return $x}}
        namespace eval two {variable x two}
        rename one::take two::take
        two::take
    }
} -result two

::tcltest::test wiki-upvar-1 {explicit level supports digit-leading names} -body {
    isolated {
        proc assign {name} {upvar 1 $name value; set value changed}
        proc caller {} {set 0a old; assign 0a; set 0a}
        caller
    }
} -result changed

::tcltest::test wiki-upvar-2 {implicit level parsing changes across releases} -body {
    isolated {
        proc assign {name} {upvar $name value; set value changed}
        proc caller {} {set 0a old; catch {assign 0a}}
        caller
    }
} -result [expr {[package vcompare [info patchlevel] 8.6] < 0}]

::tcltest::test wiki-upvar-3 {frame-forwarding wrapper links the caller variable} -body {
    isolated {
        proc link {name local} {uplevel 1 [list upvar 1 $name $local]}
        proc assign {name} {link $name value; set value changed}
        proc caller {} {set x old; assign x; return $x}
        caller
    }
} -result changed

::tcltest::test wiki-upvar-4 {naive wrapper creates a link in its own frame} -body {
    isolated {
        proc link {name local} {upvar 1 $name $local}
        proc assign {name} {link $name value; set value changed}
        proc caller {} {set x old; assign x; return $x}
        caller
    }
} -result old

::tcltest::test wiki-variable-1 {variable alternates names and assigned values} -body {
    isolated {
        namespace eval n {variable a b; list $a [info exists b]}
    }
} -result {b 0}

::tcltest::test wiki-global-1 {global wrapper must execute declaration in caller} -body {
    isolated {
        set x global
        proc link {name} {uplevel 1 [list global $name]}
        proc caller {} {link x; return $x}
        caller
    }
} -result global

::tcltest::test wiki-autoload-1 {a missing command may load from auto_index} -body {
    isolated {
        set auto_index(::late) {proc ::late {} {return loaded}}
        list [info commands ::late] [::late] [info commands ::late]
    }
} -result {{} loaded ::late}

::tcltest::test wiki-unknown-1 {unknown can make an absent head executable} -body {
    isolated {
        proc unknown {head args} {return [linsert $args 0 $head]}
        list [info commands absent] [absent fixed]
    }
} -result {{} {absent fixed}}

::tcltest::test wiki-oo-1 {namespace code preserves private my method dispatch} -constraints tcloo -body {
    isolated {
        oo::class create C {
            method hidden {x} {return $x}
            unexport hidden
            method prefix {} {namespace code [list my hidden fixed]}
        }
        set obj [C new]
        set prefix [$obj prefix]
        list [catch {$obj hidden fixed}] [eval $prefix]
    }
} -result {1 fixed}

::tcltest::test wiki-oo-2 {object deletion invalidates captured my callback} -constraints tcloo -body {
    isolated {
        oo::class create C {method hidden {} {return ok}; method prefix {} {namespace code {my hidden}}}
        set obj [C new]
        set prefix [$obj prefix]
        $obj destroy
        catch {eval $prefix}
    }
} -result 1

::tcltest::test wiki-oo-3 {forward target observes command replacement} -constraints tcloo -body {
    isolated {
        proc take x {list old $x}
        oo::class create C {forward send ::take fixed}
        set obj [C new]
        rename take saved
        proc take x {list replacement $x}
        $obj send
    }
} -result {replacement fixed}

::tcltest::test wiki-oo-4 {metaclass methods can define class methods dynamically} -constraints tcloo -body {
    isolated {
        oo::class create Meta {
            superclass oo::class
            method method {name params body} {::oo::define [self] method $name $params $body}
        }
        Meta create C
        C method value {} {return generated}
        set obj [C new]
        $obj value
    }
} -result generated

::tcltest::test wiki-oo-5 {metaclass can override new to return a non-object} -constraints tcloo -body {
    isolated {
        oo::class create Meta {superclass oo::class; method new args {return ordinary}}
        Meta create C
        set value [C new]
        list $value [info object isa object $value]
    }
} -result {ordinary 0}

::tcltest::test wiki-oo-6 {forward my resolves an internal method} -constraints tcloo -body {
    isolated {
        oo::class create C {
            method hidden {} {return internal}
            unexport hidden
            forward send my hidden
        }
        set obj [C new]
        list [catch {$obj hidden}] [$obj send]
    }
} -result {1 internal}

::tcltest::test wiki-oo-7 {method replacement resets explicit export} -constraints tcloo -body {
    isolated {
        oo::class create C {method .send {} {return old}; export .send}
        set obj [C new]
        set before [$obj .send]
        oo::define C method .send {} {return replacement}
        list $before [catch {$obj .send}]
    }
} -result {old 1}

::tcltest::cleanupTests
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
    foreach nh_guard_name {} {
        if {[namespace exists $nh_guard_name]} {namespace delete $nh_guard_name}
    }
    foreach nh_guard_name {} {unset -nocomplain $nh_guard_name}
    ::tcltest::configure -match $nh_guard_tcltest_match -skip $nh_guard_tcltest_skip -verbose $nh_guard_tcltest_verbose
    set nh_guard_remaining {}
    foreach nh_guard_name $nh_guard_procs {
        if {[llength [info commands $nh_guard_name]]} {lappend nh_guard_remaining [list command $nh_guard_name]}
    }
    foreach nh_guard_name {} {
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
LOG(create) BQ|iapp|setup|0|ownership-guard execution-namespace :: absent {{procedure ::isolated fallback isolated}} selected wiki-code-7 tcltest 2.2.8
LOG(create) BQ|iapp|redirect|0|file5 file6
LOG(create) BQ|iapp|operation|0|
LOG(create) BQ|iapp|tcltest-out|++++ wiki-code-7 SKIPPED: noAunt / :⟦TAB⟧Total⟦TAB⟧30⟦TAB⟧Passed⟦TAB⟧0⟦TAB⟧Skipped⟦TAB⟧30⟦TAB⟧Failed⟦TAB⟧0 / Number of tests skipped for each constraint: / ⟦TAB⟧1⟦TAB⟧noAunt /⟦SPACE⟧
LOG(create) BQ|iapp|tcltest-err|
LOG(create) BQ|iapp|cleanup|0|ownership-cleanup execution-namespace :: remaining {}
LOG(create) BQ|iapp|postlude|0|1 1 {}
LOG(create) BQ|iapp|done|1
RUN rc=0
LOG BQ|iapp|prelude|0|::proc 0 ::bnc6_f5_proc
LOG BQ|iapp|setup|0|ownership-guard execution-namespace :: absent {{procedure ::isolated fallback isolated}} selected wiki-code-7 tcltest 2.2.8
LOG BQ|iapp|redirect|0|file5 file6
LOG BQ|iapp|operation|0|
LOG BQ|iapp|tcltest-out|++++ wiki-code-7 SKIPPED: noAunt / :⟦TAB⟧Total⟦TAB⟧30⟦TAB⟧Passed⟦TAB⟧0⟦TAB⟧Skipped⟦TAB⟧30⟦TAB⟧Failed⟦TAB⟧0 / Number of tests skipped for each constraint: / ⟦TAB⟧1⟦TAB⟧noAunt /⟦SPACE⟧
LOG BQ|iapp|tcltest-err|
LOG BQ|iapp|cleanup|0|ownership-cleanup execution-namespace :: remaining {}
LOG BQ|iapp|postlude|0|1 1 {}
LOG BQ|iapp|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

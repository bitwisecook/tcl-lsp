# Substitution, coroutines, traces, unknown handlers, procedures and return
# options, compared with tclsh 8.4.20 to 9.1.0. Each case is named after the
# former tcl-vm unit test whose behaviour it observes.

## compiled_byte_words_keep_opaque_results
set ÿ "R\xff\x00"
string map {\x00 <NUL>} [list ${ÿ} "pre${ÿ}tail" {${ÿ}} "\$untouched\\n" [set ÿ]]

## compiled_word_parts_concatenate
set x A
set y "\x00\xff"
list [string length "${x}${y}"] [string map {\x00 <NUL>} "${x}${y}"] [string length "${y}${y}"]

## subst_keeps_array_references
set a(x\xff) V
set k x\xff
list [subst {$a($k)}] [subst {prefix${k}}]

## subst_reports_an_unclosed_index
list [catch {subst {$a(}} m] $m

## subst_without_variables_keeps_references
subst -novariables {$a($k)}

## subst_keeps_bare_dollars
subst {$ $}

## subst_scanners_keep_raw_results
set raw \xff
list [subst {pre$raw}] [subst -nocommands {[set raw]$raw}] [subst -nobackslashes {\n$raw}]

## coroutine_name_publication
namespace eval N {namespace eval Q {}}
namespace eval Q {}
set r {}
foreach name {c N::c ::N::Q::c Missing::c ::Missing::c} {
    lappend r [catch {coroutine $name yield READY} m] $m
    if {[llength [info commands $name]]} {
        lappend r [catch {$name RESUMED} m] $m
    } else {
        lappend r $::errorCode
    }
}
lappend r [namespace exists ::Missing]

## coroutine_name_in_a_namespace
namespace eval N {}
namespace eval N {
    coroutine c yield READY
    list [info commands c] [namespace which -command c] [info commands ::N::c] [c RESUMED]
}

## coroutine_info_coroutine
proc body {} {yield [info coroutine]; return [info coroutine]}
list [coroutine c body] [c] [info coroutine]

## coroutine_injection_order
proc collector {args} {lappend ::log $args; yield}
proc body {} {set r [yield READY]; lappend ::log resumed:$r; return DONE}
coroutine c body
set ::log {}
coroinject c lappend ::log A PA
coroinject c lappend ::log B PB
list [c RESUMED] $::log

## coroutine_injection_error_continues
proc body {} {set r [yield READY]; lappend ::log resumed:$r; return DONE}
coroutine c body
set ::log {}
coroinject c lappend ::log A
coroinject c error B_ERROR
list [catch {c RESUMED} m] $m $::log [info commands c]

## coroutine_probe_and_type
proc body {} {yield READY; return DONE}
coroutine c body
list [catch {coroprobe c set x 1} m] $m [catch {::tcl::unsupported::corotype c} m] $m [catch {rename c r} m] $m [r]

## yieldto_resumes_with_arguments
proc collector {args} {return $args}
proc body {} {set r [yieldto collector A B]; return [list got $r]}
list [catch {coroutine c body} m] $m [catch {c X Y} m] $m

## unknown_trace_prefix_with_a_numeric_name
proc 7 {} {}
proc observe {args} {lappend ::seen $args}
trace add command 7 delete [list observe prefix]
rename 7 {}
set ::seen

## unknown_handler_lookup_follows_a_replacement
proc h\xff {args} {return FIRST}
namespace unknown h\xff
set first [missing]
proc h\xff {args} {return SECOND}
list $first [missing]

## procedure_parse_failure_reports_the_missing_brace
proc p {} "set x \{"
list [catch p m] $m

## procedure_activation_keeps_the_invocation_words
proc p {args} {info level 0}
list [p original-argument] [eval [list p a b]]

## return_options_overlay_keeps_extra_keys
proc p {} {return -code error -errorcode INNER -private carried MESSAGE}
list [catch p r o] $r [dict get $o -private] [dict get $o -errorcode] [dict get $o -level]

## return_options_with_a_bad_level
list [catch {return -level NOT_AN_INTEGER x} m] $m [catch {return -code bogus x} m] $m

## return_options_level_counts_frames
proc inner {} {return -level 2 FROM_INNER}
proc outer {} {inner; return FROM_OUTER}
outer

## info_complete_and_partial_scripts
list [info complete "set x \$\{a\{"] [info complete "set x \""] [info complete "set x \["] [info complete {set x {a}}]

## error_info_of_a_nested_error
proc p {} {error INNER}
catch {p}
set ::errorInfo

## after_with_a_bad_duration
list [catch {after bad} m] $m [catch {after -1 {set ::never 1}} m] [info exists ::never]

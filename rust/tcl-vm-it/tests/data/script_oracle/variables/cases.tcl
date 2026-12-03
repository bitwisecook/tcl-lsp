# Variables, links, unset and variable traces, compared with tclsh 8.4.20 to
# 9.1.0. Each case is named after the former tcl-vm unit test whose
# behaviour it observes.

## whole_array_unset_preserves_constant_error
const c 1
list [catch {unset c} m] $m $::errorCode [catch {array unset c} m] $m [info exists c]

## selected_array_member_lives_through_a_parent_unset_trace
proc observe {name element op} {lappend ::seen $name $element $op}
array set a {x OLD}
trace add variable a unset observe
unset a(x)
list $::seen [array exists a] [array get a]

## selected_array_member_refilled_by_a_parent_unset_trace
proc refill {name element op} {lappend ::seen $element; set ::a(x) REFILL}
array set a {x OLD}
trace add variable a unset refill
unset a(x)
list $::seen [array get a]

## selected_array_member_whose_root_a_parent_unset_trace_destroys
proc destroy {name element op} {lappend ::seen $element $op; if {$element ne ""} {unset ::a}}
array set a {x OLD y KEEP}
trace add variable a unset destroy
unset a(x)
list $::seen [info exists a]

## quiet_unset_preserves_lookup_misses
set ::seed old
list [catch {unset -nocomplain ::missing_ns::x ::missing_ns::a(k) absent} m] $m [catch {unset ::missing_ns::x} m] $m [catch {unset absent} m] $m $::seed

## unset_of_a_missing_element
array set arr {k held}
list [catch {unset arr(absent)} m] $m [catch {unset -nocomplain arr(absent)} m] $m [array get arr]

## namespace_links_keep_array_parts
set arr(k) VALUE
proc p {} {upvar #0 arr(k) alias; set alias}
p

## namespace_links_reject_a_defined_local
set arr(k) VALUE
proc p {} {set alias LOCAL; list [catch {upvar #0 arr(k) alias} m] $m $alias}
p

## upvar_and_unset_keep_the_target_entry
proc p {} {
    upvar 1 target alias
    set alias 7
    unset ::target
    set e [info exists ::target]
    set alias 8
    list $e $::target
}
p

## upvar_to_an_element_then_unset_the_array
proc p {} {
    upvar #0 a(k) alias
    set alias 1
    unset ::a
    set alias 2
    list [array exists ::a] [array get ::a]
}
p

## native_observer_read_trace_error_message
proc fail {args} {error "actual callback Guest error"}
set x BEFORE
trace add variable x read fail
set code [catch {set x} m]
set result [list $code $m $::errorCode]
trace remove variable x read fail
lappend result [set x]

## native_observer_write_trace_error_info
proc fail {args} {error "actual callback Guest error"}
set x BEFORE
trace add variable x write fail
list [catch {set x changed} m] $m $::errorInfo $x

## quiet_scalar_and_element_exists_ignore_trace_errors
proc fail {args} {error "callback error"}
set x 1
set a(k) 1
trace add variable x read fail
trace add variable a read fail
list [info exists x] [info exists a(k)] [info exists a]

## quiet_trace_restores_the_result
proc quiet {args} {set ::touched 1}
set x BEFORE
trace add variable x read quiet
list [set x] $::touched

## unset_trace_of_a_taken_variable_runs_once
proc observe {name element op} {lappend ::seen $op}
set x 1
trace add variable x unset observe
unset x
list $::seen [info exists x]

## array_search_slots
array set a {k v}
set s [array startsearch a]
list [array anymore a $s] [array nextelement a $s] [array anymore a $s] [array donesearch a $s] [catch {array nextelement a $s} m] $m

## namespace_variable_queries
namespace eval N {variable v 1; variable u}
list [lsort [info vars N::*]] [info exists N::v] [info exists N::u] [namespace which -variable N::v] [catch {set N::u} m] $m

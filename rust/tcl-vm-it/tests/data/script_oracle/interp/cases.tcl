# Child interpreters, aliases and hidden commands, compared with tclsh 8.4.20
# to 9.1.0. Each case is named after the former tcl-vm unit test whose
# behaviour it observes.

## command_visibility_invalid_hidden_token
proc held {} {}
list [catch {interp hide {} held a::b} m] $m $::errorCode

## command_visibility_hide_non_global
namespace eval N {proc q {} {}}
list [catch {interp hide {} N::q} m] $m $::errorCode

## command_visibility_expose_non_global
proc kept {} {return KEPT}
interp hide {} kept held
set r {}
foreach destination {::root :: N::q} {
    lappend r [catch {interp expose {} held $destination} m] $m $::errorCode
}
lappend r [interp hidden]

## command_visibility_missing_command
list [catch {interp hide {} missing} m] $m $::errorCode

## command_visibility_missing_hidden
list [catch {interp expose {} N::missing allowed} m] $m $::errorCode

## command_visibility_already_hidden
proc held {} {}
proc other {} {}
interp hide {} other held
list [catch {interp hide {} held} m] $m $::errorCode

## command_visibility_command_exists
proc kept {} {}
proc other {} {}
interp hide {} kept held
list [catch {interp expose {} held other} m] $m $::errorCode

## command_visibility_invoke_hidden_missing
list [catch {interp invokehidden {} N::missing} m] $m $::errorCode

## exposed_slots_allow_an_empty_name
proc kept {} {return KEPT}
interp hide {} kept held
interp expose {} held ""
list [interp hidden] [{}]

## hidden_tokens_index_exact_bytes
proc c\xff {} {return [lindex [info level 0] 0]}
interp hide {} c\xff h\xff
set r [list [interp hidden] [interp invokehidden {} h\xff]]
interp expose {} h\xff q\xff
lappend r [interp hidden] [q\xff]

## hidden_tokens_with_nul
proc c {} {return [string map {\x00 <NUL>} [lindex [info level 0] 0]]}
interp hide {} c "t\x00z"
set r [list [string map {\x00 <NUL>} [interp hidden]] [interp invokehidden {} "t\x00z"]]
interp expose {} "t\x00z" "m\x00z"
lappend r [llength [info commands "m\x00z"]] [llength [info commands m]]

## alias_query_keeps_late_binding_and_refuses_a_loop
interp create child
interp alias child ::Other::back {} notDefined
child eval {namespace eval ::Other {}}
interp alias child back {} front
list [catch {interp alias {} front child back} m] $m [info commands front] [child eval {info commands back}] [interp alias child back]

## alias_to_a_deleted_child_interpreter
interp create child
interp alias {} holder child missing
interp delete child
list [catch {holder} m] $m [info commands holder]

## alias_source_refuses_then_a_later_alias_publishes
interp create child
interp alias {} withdrawnAlias child list
interp alias {} laterAlias child list
list [withdrawnAlias a b] [laterAlias c] [lsort [interp aliases]]

## child_core_uses_its_own_bootstrap_values
set ::changed parent
interp create child
list [child eval {info exists changed}] [child eval {llength [info commands set]}] [child eval {info exists tcl_version}]

## hidden_namespace_restores_the_frame
proc refuse {} {uplevel 1 {namespace current}}
namespace eval Chosen {}
interp hide {} refuse held
list [interp invokehidden {} -namespace Chosen held] [namespace current] [interp invokehidden {} held]

## child_alias_publication
interp create child
interp alias child ::r2286 {} list VALUE
list [child eval ::r2286 x] [child eval {interp aliases}]

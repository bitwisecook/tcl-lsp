# Command dispatch, argument errors, frame levels and procedure bodies,
# compared with tclsh 8.4.20 to 9.1.0. These replace `tcl-vm`'s former
# `command::tests`; each case is named after the test whose behaviour it
# observes.

## c84_primitive_failure_int_getter_error_code
set ::errorCode {SEEDED CODE}
list [catch {string repeat a bad} m] $m $::errorCode

## c84_primitive_failure_wide_getter_error_code
set ::errorCode {SEEDED CODE}
set x 1
list [catch {incr x bad} m] $m $::errorCode

## c84_primitive_failure_double_getter_error_code
set ::errorCode {SEEDED CODE}
list [catch {format %f bad} m] $m $::errorCode

## c84_primitive_failure_boolean_getter_error_code
set ::errorCode {SEEDED CODE}
list [catch {fconfigure stdout -blocking bad} m] $m $::errorCode

## fconfigure_blocking_requires_a_strict_boolean
set results {}
foreach value {bad 2 0.5 0x1 o {no way} 0 1 tru off} {
    set code [catch {fconfigure stdout -blocking $value} message]
    if {$code} {
        lappend results [list $code $message $::errorCode]
    } else {
        lappend results [list $code $message]
    }
}
set results

## checked_expression_power_operator
list [catch {expr {2 ** 3}} m] $m

## checked_expression_power_operator_unbraced
list [catch {expr 2**3} m] $m

## expression_source_uses_the_release_numeral_grammar
list [catch {expr {0d10}} m] $m [catch {expr {0o10}} m] $m [catch {expr {0b10}} m] $m [catch {expr {010}} m] $m

## hidden_options_follow_the_release_index_table
proc hp {args} {list [uplevel 1 {namespace current}] $args}
interp hide {} hp hiddenSet
namespace eval chosen {}
list [catch {interp invokehidden {} -namespace chosen hiddenSet 1} m] $m [catch {interp invokehidden {} -- hiddenSet 2} m] $m [catch {interp invokehidden {} -global hiddenSet 3} m] $m [catch {interp invokehidden {} -- -namespace 4} m] $m

## incr_of_a_missing_variable_follows_the_release
list [catch {incr n} m] $m

## incr_of_a_missing_array_element_follows_the_release
list [catch {incr a(k)} m] $m

## incr_of_a_missing_array_element_through_a_variable_name_follows_the_release
proc incrementGlobalElement {} {
    global b
    set code [catch {incr b(k)} message]
    list $code $message [array exists b]
}
set variableName a(k)
list [catch {incr $variableName} m] $m [incrementGlobalElement]

## legacy_bareword_errors_name_the_function
list [catch {expr {nope}} m] $m $::errorCode [catch {expr {abs}} m] $m $::errorCode

## native_wrong_arguments_message_names_the_usage
list [catch {upvar} m] $m $::errorCode

## original_frame_selectors_from_level_one
proc p {level} {list [catch {uplevel $level {info level}} m] $m}
set r {}
foreach level [list 1 "1\x00X" #1 "#1\x00X" -1 +1 01 1.0 NaN 2147483648 4294967295 0 bad] {
    lappend r [string map {\x00 <NUL>} [p $level]]
}
set r

## original_frame_selectors_for_upvar
proc p {level} {list [catch {upvar $level g local; set local} m] $m}
set g G
set r {}
foreach level [list 1 #0 "#0\x00X" -1 +1 01 1.0 0 bad] {
    lappend r [string map {\x00 <NUL>} [p $level]]
}
set r

## physical_procedure_capture_with_a_nul_body
proc p args "\x00"
list [catch p m] [string map {\x00 <NUL>} $m] [string map {\x00 <NUL>} [info body p]] [info args p]

## procedure_body_capture_string
proc p {} {return OK}
list [p] [info body p]

## procedure_body_capture_list
proc p {} [list return OK]
list [p] [info body p]

## procedure_body_capture_byte_array
proc p {} [binary format a* {return OK}]
list [p] [info body p]

## procedure_body_capture_unparsable
proc p {} {set value "}
list [catch p m] $m [info body p]

## procedure_body_capture_nul_inside
proc p {} "return OK\x00error BA"
list [catch p m] $m [string map {\x00 <NUL>} [info body p]]

## return_level_replacement_keeps_opaque_options
proc q {} {return -level 1 -opaque\xffTAIL VALUE\xffTAIL R}
list [catch q r o] $r [dict get $o -opaque\xffTAIL] [dict get $o -level]

## script_object_keeps_opaque_counted_source
string map {\x00 <NUL>} [eval "set opaque {\xff\x00TAIL}; set opaque"]

## formal_list_capture_rejects_an_unbalanced_list
list [catch {proc p "\{" {return SAME}} m] $m [info commands p]

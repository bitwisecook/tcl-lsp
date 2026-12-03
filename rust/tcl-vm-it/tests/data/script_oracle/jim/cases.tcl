# Jim Tcl behaviour, compared with jimsh 0.84. Each case is named after the
# former tcl-vm unit test whose behaviour it observes.

## canonical_uses_the_current_namespace
namespace eval 42 {
    list [namespace canonical] [namespace canonical ::target] [namespace canonical child] [namespace canonical 84 child]
}

## equal_explicit_prefix_does_not_use_the_current_namespace
namespace eval 42 {namespace canonical 42 child}

## parent_reaches_the_current_namespace_only_without_an_operand
namespace eval 42 {list [namespace parent] [namespace parent absent] [namespace current]}

## qualifiers_and_tail_of_unqualified_names
list [namespace qualifiers absent] [namespace qualifiers :] [namespace qualifiers ""] [namespace qualifiers ::] [namespace tail absent] [namespace tail ::]

## namespace_text_preserves_byte_names
list [string map {\x00 <NUL>} [namespace tail "a\x00z::p"]] [namespace tail n::\xff] [namespace qualifiers a\xc0\x80z::p]

## jim_export_clear_is_a_no_op
namespace export -clear

## jim_code_helper_builds_an_inscope_prefix
set c [namespace code "command\xff tail"]
list [llength $c] [lindex $c 0] [lindex $c 1] [lindex $c 2] [lindex $c 3]

## jim_code_recognises_its_own_prefix
list [namespace code {::namespace inscope }] [namespace code {::namespace inscope :: cmd}] [namespace code {namespace inscope :: cmd}] [namespace code "::namespace inscope \x00"]

## jim_code_in_a_namespace
namespace eval N {namespace code {cmd tail}}

## current_lsort_failure_is_reported_by_the_selected_jim_parser
list [catch {info __absent__} m] $m

## jim_repeat_takes_an_expression_count
list [string repeat ab 1+1] [catch {string repeat ab bogus} m] $m

## jim_regsub_duplicate_and_match_consumers
regsub -all a aba X

## jim_regexp_rejects_an_unbalanced_bracket
regexp {[} anything

## legacy_bareword_errors_use_fixed_function_names
list [catch {expr {nope}} m] $m [catch {expr {abs}} m] $m

## jim_core_alias_query_keeps_prefix_and_members
alias ::original_prefix_alias list 17
list [info alias ::original_prefix_alias] [::original_prefix_alias] [::original_prefix_alias x]

## jim_safe_index_evaluates_expressions
set r {}
foreach source {{0 && sqrt(1)} {1 ? 0 : $absent} {0 && [error REACHED]} {1 ? 0 : "$absent"} int(0) 0+1 {0 && absent(1)} {[error REACHED]} {$absent} sqrt(0)} {
    lappend r [list [catch {lindex {a b c} $source} m] $m]
}
set r

## jim_subst_expression_and_raw_variable
set raw "\xff"
list [subst {pre$(1+2)$raw}] [subst -novariables {$(1+2)}] [catch {subst {$(k)}} m] $m

## jim_append_batch_keeps_the_receiver
set v BASE
append v 1 2 3
set v

## jim_aliases_keep_their_target_across_unset
set v 1
proc caller {} {upvar v a; set r [list $a]; unset a; set a 2; lappend r $a $::v}
caller

## jim_absolute_link_target_strips_its_prefix
set v 1
proc caller {} {upvar ::::v alias; set alias}
caller

## jim_local_command_is_removed_with_its_frame
proc original_local {} {return OUTER}
proc p {} {local proc original_local {} {return INNER}; original_local}
list [p] [original_local]

## jim_error_frames_report_the_failing_command
proc fail {} {error fail}
list [catch {fail} m] $m [lindex [info stacktrace] 0] [lindex [info stacktrace] 3]

## jim_increment_dictionary_sugar
set d {k 4}
list [catch {incr d(k)} m] $m [catch {incr d(missing)} m] $m $d [catch {incr d(k) BAD} m] $m

## jim_increment_of_a_missing_variable
list [catch {incr n} m] $m [catch {incr n 2} m] $m

## jim_original_frame_selectors
proc p {level} {list [catch {uplevel $level {info level}} m] $m}
set r {}
foreach level [list 1 "1\x00X" #1 "#1\x00X" -1 +1 01 1.0 NaN 2147483648 4294967295 0 bad "#1 " #9223372036854775808 #-0x8000000000000000 #-0 #0o1] {
    lappend r [string map {\x00 <NUL>} [p $level]]
}
set r

## jim_procedure_body_capture
proc p {} {return OK}
proc q {} [list return OK]
proc r {} {set value "}
list [p] [info body p] [q] [info body q] [catch r m] $m [info body r]

## jim_info_body_of_a_procedure
proc p {a b} {return [list $a $b]}
list [info body p] [info args p] [catch {info body absent} m] $m [catch {info body list} m] $m

## jim_namespace_variable_queries
namespace eval N {variable v 1}
list [info exists N::v] [set N::v] [catch {set N::u} m] $m

## jim_script_execution_callbacks
proc inspect {args} {lappend ::seen $args; return [llength $args]}
set v V
set ::seen {}
list [eval {inspect X; inspect Y}] [catch {eval {inspect X; set x {bad}}} m] $m [catch {eval {inspect X; inspect [error FAIL]}} m] $m [eval {inspect {*}{X Y}}] [eval {inspect pre${v}post}] $::seen

## jim_source_length_of_a_list_source
set l [list A B]
list [llength $l] [string length $l] [lindex $l end]

## jim_try_leading_switches
set r {}
foreach code {0 1 2} {
    lappend r [catch {try {return -code $code body} on $code {message options} {set message}} m] $m
}
set r

## jim_switch_command_matcher
proc matcher {a b} {string equal $a $b}
list [switch -command matcher X {X {list MATCH}}] [switch -command matcher Y {X {list MATCH} default {list NONE}}]

## jim_bareword_errors_keep_no_error_code
list [catch {expr {nope}} m] $m [info exists ::errorCode]

## jim_string_operations_on_bytes
set s "a\xffb"
list [string length $s] [string index $s 1] [string range $s 1 end] [string reverse $s] [string first b $s]

## jim_array_read_keeps_distinct_raw_keys
array set a [list raw 1 \xff 2]
list [set a(raw)] [set a(\xff)] [lsort [array names a]]

## jim_range_and_seek_counts
set r [list]
foreach n {0 1 3} {lappend r [lrange {a b c d} $n end]}
set r

## jim_seek_before_the_start_reports_the_path
set name /tmp/tcl-vm-oracle-jim-seek.txt
set f [open $name w]
puts -nonewline $f abcdef
close $f
set f [open $name r]
set r [list [catch {seek $f -1} m] [string map [list $name FILE] $m] [catch {seek $f bad junk} m] [string map [list $f CHAN] $m] [tell $f]]
close $f
file delete $name
set r

## jim_public_source_evaluates_nested_namespace_procedures
namespace eval N {}
proc N::p {} {return VALUE}
list [N::p] [set {raw\xff} COUNTED] [catch {{dict update} d k v {}} m] $m

## jim_alias_query_of_a_missing_name
list [catch {info alias missing} m] $m

## origin_canonical_root_relative_name
list [namespace origin ::::puts] [namespace origin puts] [catch {namespace origin nosuch} m] $m

## jim_alias_creation_to_itself
list [catch {alias self self} m] $m [info alias self] [catch {self} m] $m

## jim_alias_cycle_in_a_native_callback
alias first second
alias second ::first
list [catch {switch -command first X {X {list MATCH}}} m] $m

## jim_alias_cycle_in_a_namespaced_native_callback
namespace eval N {alias first second; alias second first; list [catch {switch -command first X {X {list MATCH}}} m] $m}

## jim_alias_can_call_a_recursive_procedure
proc count {n} {if {$n == 0} {return done}; next [expr {$n - 1}]}
alias next count
next 3

## jim_catch_wraps_numeric_selectors
list [catch {catch -no64 {error x} body} m] $m $body [catch {catch -64 {list done}} m] $m [catch {catch -65 {error wrapped}} m] $m

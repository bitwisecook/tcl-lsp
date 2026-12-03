# Expressions, math functions, index arithmetic and increments, compared with
# tclsh 8.4.20 to 9.1.0. Each case is named after the former tcl-vm unit test
# whose behaviour it observes.

## original_expression_bytes_keep_leaf_values
set \xff 7
list [string map {\x00 <NUL>} [expr "\"\xff\x00tail\""]] [string map {\x00 <NUL>} [expr "{\xff\x00tail}"]] [expr "\${\xff}"] [expr "\"\${\xff}\""] [expr "0 && \"\${\xffmissing}\""]

## reached_operand_error_codes_follow_the_release_arithmetic
list [catch {expr {"invalid" + 1}} m] $m $::errorCode

## reached_operand_error_codes_follow_the_release_boolean
set v invalid
list [catch {if {$v} {}} m] $m $::errorCode

## tcl84_expr_uses_the_release_math_table
list [expr {sqrt(4)}] [catch {expr {user_supplied(1)}} m] $m [catch {::tcl::mathfunc::sqrt 4} m] $m

## tcl84_expr_sees_a_replaced_mathfunc_command
proc ::tcl::mathfunc::sqrt {x} {return 99}
list [expr {sqrt(4)}] [::tcl::mathfunc::sqrt 4]

## fixed_math_consumes_only_its_arguments
list [expr {abs(-4)}] [expr {pow(2,3)}] [expr {rand() >= 0 && rand() < 1}]

## fixed_math_is_independent_of_same_spelled_commands
proc ::tcl::mathfunc::abs {x} {return COMMAND_SHADOW}
expr {abs(-4)}

## fixed_math_compiled_before_a_replacement
proc p {} {expr {abs(-4)}}
set before [p]
proc ::tcl::mathfunc::abs {x} {return COMMAND_SHADOW}
list $before [p]

## fixed_math_dispatch_is_independent_of_the_command_namespace
set before [namespace exists ::tcl::mathfunc]
namespace eval ::tcl::mathfunc {}
proc ::tcl::mathfunc::abs {x} {return 99}
set expression {abs(-4)}
list $before [expr {abs(-4)}] [expr $expression] [::tcl::mathfunc::abs -4]

## fixed_math_preserves_the_numeric_failure
list [catch {expr {abs("not-a-number")}} m] $m $::errorCode

## fixed_math_requires_its_arity
list [catch {expr {abs()}} m] $m [catch {expr {abs(1,2)}} m] $m

## safe_index_rejects_lazy_forms
set r {}
foreach source {{0 && absent(1)} {1 ? 0 : absent(1)} {0 && sqrt()} {1 ? 0 : sqrt(1,2)} sqrt(0) {$absent} {[error REACHED]} {"$absent"} {0 && sqrt(1)} {1 ? 0 : $absent} {0 && [error REACHED]} {1 ? 0 : "$absent"} int(0) 0+1 end-1 end+0 1-1} {
    lappend r [list [catch {string index abc $source} m] $m]
}
set r

## native_increment_overflow_keeps_the_full_integer
set a 9223372036854775807
set b -9223372036854775808
list [catch {incr a} m] $m [catch {incr b -1} m] $m [catch {incr a -1} m] $m

## original_arithmetic_context_preserves_operand_failure
list [expr {6 + 18}] [catch {expr {"not_numeric" + 18}} m] $m $::errorCode

## original_expression_source_preparation_keeps_cache
set e {6 + 18}
list [expr $e] [expr $e] [expr "$e"]

## original_public_debug_numeric_boolean
list [string is boolean 1.5] [catch {if {1.5} {set x yes} else {set x no}} m] $m [catch {if {"bad"} {}} m] $m

## the_vm_registers_no_mathop_command_beyond_the_operators
lsort [info commands ::tcl::mathop::*]

## math_dispatch_keeps_integer_results
list [::tcl::mathfunc::entier 0x10] [expr {entier(0x10)}] [::tcl::mathfunc::abs -18446744073709551617] [catch {::tcl::mathfunc::double not_a_number} m] $m

## math_classification_and_boolean_workers
list [catch {fpclassify NaN} m] $m [catch {::tcl::mathfunc::bool tru} m] $m

## integer_format_of_a_big_magnitude
list [catch {format %lld 18446744073709551617} m] $m [catch {format %d 06} m] $m

## logical_sides_compare_wide_strings
list [expr {"4294967296" == "4294967296"}] [expr {4294967296 && 4294967296}] [expr {"4294967296" eq "4294967296"}]

## numeric_comparison_falls_back_to_strings
list [expr {17 == "17"}] [expr {"17" < "9"}] [expr {"a" < "b"}] [expr {"0x11" == 17}]

## cached_double_normalises_its_string
set d 1.0
list [expr {$d + 0}] [expr {double(1)}] [expr {1e300*1e10}] [catch {expr {1/0.0}} m] $m [catch {expr {sqrt(-1)}} m] $m $::errorCode

## double_range_errors_follow_the_expression_release
set large 1e300
set expression {$large * 1e10}
set bracedStatus [catch {expr {$large * 1e10}} bracedResult]
set bracedCode {}
if {$bracedStatus} {set bracedCode $::errorCode}
set dynamicStatus [catch {expr $expression} dynamicResult]
set dynamicCode {}
if {$dynamicStatus} {set dynamicCode $::errorCode}
list $bracedStatus $bracedResult $bracedCode $dynamicStatus $dynamicResult $dynamicCode

# Namespace commands, compared with tclsh 8.4.20 to 9.1.0. Each case is named
# after the former tcl-vm unit test whose behaviour it observes.

## export_clear_control_is_exact_leading
namespace eval n {
    namespace export before
    namespace export -clear p -clear
    namespace export
}

## export_clear_only_as_first_word
namespace eval n {
    namespace export before
    namespace export p -clear
    namespace export
}

## export_abbreviated_clear_is_a_pattern
namespace eval n {
    namespace export before
    namespace export -cl p
    namespace export
}

## export_double_dash_is_a_pattern
namespace eval n {
    namespace export before
    namespace export -- p
    namespace export
}

## export_invalid_pattern_keeps_prior_commits
namespace eval n {
    namespace export before
    list [catch {namespace export -clear kept ::invalid later} message] $message [namespace export]
}

## namespace_error_logging_reaches_later_words_export
catch {namespace export ::invalid 42}
set ::errorInfo

## namespace_error_logging_reaches_later_words_import
catch {namespace import unqualified 42}
set ::errorInfo

## parent_without_operand_uses_the_entered_namespace
namespace eval ::outer::inner {namespace parent}

## parent_of_a_deleted_current_namespace
namespace eval ::outer::inner {
    namespace delete ::outer::inner
    namespace parent
}

## code_retains_prefix_namespace_inscope_trailing_space
namespace code {::namespace inscope }

## code_retains_prefix_rooted_inscope_command
namespace code {::namespace inscope :: cmd}

## code_retains_prefix_unrooted_inscope_command
namespace code {namespace inscope :: cmd}

## code_retains_prefix_single_colon
namespace code {:namespace inscope :: cmd}

## code_retains_prefix_four_colons
namespace code {::::namespace inscope :: cmd}

## code_retains_prefix_wide_spaces
namespace code {namespace    inscope :: cmd}

## code_retains_prefix_tab
namespace code "namespace\tinscope :: cmd"

## code_retains_prefix_joined_xx
namespace code namespaceinscopeXX

## code_retains_prefix_joined_x
namespace code namespaceinscopeX

## code_retains_prefix_inscope_x
namespace code {::namespace inscopeX}

## code_retains_prefix_nul
namespace code "::namespace inscope \x00"

## code_in_a_named_namespace
namespace eval opaque\xff {namespace code {command tail}}

## code_wraps_ordinary_script_list_shape
set c [namespace code {command tail}]
list [llength $c] [lindex $c 0] [lindex $c 1] [lindex $c 2] [lindex $c 3]

## code_wrong_arity
namespace code

## current_wrong_arity
namespace current extra

## current_and_code_wrong_arity_under_a_renamed_command
rename namespace {n s}
set r [list [catch {{n s} current extra} m] $m [catch {{n s} code} m] $m]
rename {n s} namespace
set r

## namespace_text_tail_and_qualifiers
list [namespace tail a::b::p] [namespace tail n::\xff] [namespace qualifiers a\xc0z::p] [namespace qualifiers ::] [namespace tail ::] [namespace qualifiers absent] [namespace tail :]

## namespace_text_tail_with_nul
string map {\x00 <NUL>} [namespace tail "a\x00z::p"]

## namespace_text_qualifiers_with_nul
string map {\x00 <NUL>} [namespace qualifiers "a\x00z::p"]

## namespace_parent_canonical_forms
namespace eval ::outer::inner {}
list [namespace parent ::outer::inner] [namespace parent ::outer] [namespace parent ::] [catch {namespace parent ::absent} m] $m

## namespace_origin_and_which
namespace eval N {proc p {} {}; namespace export p}
namespace eval M {namespace import ::N::p}
list [namespace origin ::M::p] [namespace which -command ::M::p] [namespace which -command ::::puts] [namespace origin ::::puts] [catch {namespace origin nosuch} m] $m

## namespace_which_variable
set ::gv 1
namespace eval N {variable nv 2}
list [namespace which -variable gv] [namespace eval N {namespace which -variable nv}] [namespace which -variable absent] [catch {namespace which -namespace x} m] $m

## namespace_unknown_handler_root
list [namespace unknown] [namespace unknown {::unknown tag}] [namespace unknown] [namespace unknown " \t "] [namespace unknown]

## ensemble_create_and_query_namespace
namespace eval ::held {namespace ensemble create -command ::E}
list [namespace ensemble configure ::E -namespace] [dict get [namespace ensemble configure ::E] -namespace]

## ensemble_namespace_after_namespace_deletion
namespace eval ::held {proc a {} {return A}; namespace export a; namespace ensemble create -command ::E}
namespace delete ::held
list [info commands ::E] [catch {E a} m] $m

## ensemble_explicit_subcommands_restrict_the_map
proc ::target {args} {return T$args}
namespace ensemble create -command ::E -map {a ::target b ::target} -subcommands {a}
list [E a 1] [catch {E b} m] $m

## ensemble_map_query_after_rename
proc ::target {args} {return T}
namespace ensemble create -command ::E -map {a ::target}
rename ::E ::F
list [namespace ensemble configure ::F -map] [namespace ensemble exists ::E] [namespace ensemble exists ::F]

## ensemble_counted_map_keys
namespace ensemble create -command ::E -map [dict create m\x00left {::set selected FIRST} m\x00right {::set selected SECOND}] -subcommands [list m\x00left]
list [catch {E m\x00left} m] [string map {\x00 <NUL>} $m] [catch {E m\x00right} m] [string map {\x00 <NUL>} $m]

## ensemble_options_follow_the_release_table
namespace ensemble create -command ::E
list [catch {namespace ensemble configure ::E -parameters} m] $m [catch {namespace ensemble configure ::E -p} m] $m [lsort [dict keys [namespace ensemble configure ::E]]]

## ensemble_raw_namespace_names
namespace eval ::raw\xff {namespace ensemble create -command ::E1}
namespace eval ::raw\xfe {namespace ensemble create -command ::E2}
list [namespace ensemble configure ::E1 -namespace] [namespace ensemble configure ::E2 -namespace] [namespace exists ::raw\xff]

## import_of_a_missing_namespace_member
list [catch {namespace import ::missing::member} m] $m [info commands member]

## procedure_artifacts_with_colliding_display_paths
namespace eval a: {namespace eval b {proc p {} {return SAME}}}
namespace eval a {namespace eval :b {proc p {} {return OTHER}}}
list [catch {a:::b::p} m] $m [namespace eval a: {namespace children}] [lsort [namespace eval a {namespace children}]]

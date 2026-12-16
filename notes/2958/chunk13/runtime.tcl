source [lindex $argv 0]
proc report {label args} {
    set status [catch $args result]
    if {$status == 0} {
        puts [list $label $status $result]
    } else {
        puts [list $label $status $result $::errorCode]
    }
}
report catch-value catch_value alpha
report catch-cond catch_condition alpha
report catch-stmt catch_statement alpha
report catch-result catch_result alpha
report catch-options catch_options alpha
report catch-invoked-outer catch_invoked_outer alpha
report catch-error-local catch_error_local
report list-exists list_exists
report list-exists-value list_exists_value
report list-stmt list_stmt {a b}
report list-value list_value {a b}
report lindex-stmt lindex_stmt {a b}
report lindex-value lindex_value {a b}
report lindex-invalid lindex_stmt [format %c 123]
report expr-word expr_word 2
report expr-word-string expr_word {2 * 3}
report expr-word-leading-space expr_word { 2}
report expr-word-malformed expr_word {2 * *}
report expr-braced expr_braced 2
report expr-braced-string expr_braced {2 * 3}
report expr-value expr_value 2
report expr-value-string expr_value {2 * 3}
report expr-bare-value expr_bare_value { 2 * 3 }
report expr-word-literal expr_word_literal
if {[package vcompare [info tclversion] 8.5] >= 0} {
    report expr-word-expansion expr_word_expansion {2 + 3}
}

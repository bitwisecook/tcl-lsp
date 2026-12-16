proc catch_value {x} {set rc [catch {set q $x}]}
proc catch_condition {x} {if {[catch {set q $x}]} {}}
proc catch_statement {x} {catch {set q $x}}
proc catch_result {x} {set rc [catch {set q $x} m]}
proc catch_options {x} {set rc [catch {set q $x} m o]}
proc catch_invoked_outer {x} {identity [catch {set q $x}]}
proc catch_error_local {} {set rc [catch {set q $missing} m]; list $rc $m [info exists q]}
proc identity {x} {return $x}
proc list_exists {} {list [info exists pub]}
proc list_exists_value {} {set y [list [info exists pub]]}
proc list_stmt {x} {list $x}
proc list_value {x} {set y [list $x]}
proc lindex_stmt {x} {lindex $x 0}
proc lindex_value {x} {set y [lindex $x 0]}
proc expr_word {x} {puts [expr $x+1]}
proc expr_braced {x} {puts [expr {$x+1}]}
proc expr_value {x} {set y [expr $x+1]}
proc expr_bare_value {x} {set y [expr $x]}
proc expr_word_literal {} {puts [expr 2+1]}
proc expr_word_expansion {x} {puts [expr {*}$x]}

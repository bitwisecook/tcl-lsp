namespace eval ::n {variable v 9}
proc p {} {puts [list $::n::v $::::n::v [expr {$::::n::v + 1}] [expr {$::n:::v + 1}]]}; p

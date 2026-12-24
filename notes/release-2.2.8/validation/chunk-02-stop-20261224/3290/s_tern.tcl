set argc 1; package require tcltest
::tcltest::test t d -body {if {$argc} {set a(k) 1}; puts [expr {[info exists a(k)] ? $a(k) : 0}]}

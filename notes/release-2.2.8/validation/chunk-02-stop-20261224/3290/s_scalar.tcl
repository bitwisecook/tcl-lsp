set argc 1; package require tcltest
::tcltest::test t d -body {set a 1; if {$argc} {unset a}; if {[info exists a]} {puts $a}}

package require tcltest
::tcltest::test t1 {d} -body {set x 1}
if {[llength $::argv] > 5} {puts hi}
::tcltest::test t2 {d} -body {puts $x}

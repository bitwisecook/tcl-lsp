package require tcltest
::tcltest::test t1 {d} -body {upvar 0 g y; puts $y}

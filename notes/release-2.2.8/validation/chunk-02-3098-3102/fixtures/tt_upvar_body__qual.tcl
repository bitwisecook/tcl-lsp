package require tcltest
set g 1
::tcltest::test t1 {d} -body {upvar 0 g y; puts $y}

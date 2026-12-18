package require tcltest
::tcltest::test t1 {d} -body {upvar #0 g y; set y 1}
::tcltest::test t2 {d} -body {puts $g}

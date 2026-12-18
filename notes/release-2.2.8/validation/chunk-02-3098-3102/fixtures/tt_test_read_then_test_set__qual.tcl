package require tcltest
::tcltest::test t1 {d} -body {puts $x}
::tcltest::test t2 {d} -body {set x 1}

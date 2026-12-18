package require tcltest
::tcltest::test t1 {d} -body {set x 1} -cleanup {puts $x}

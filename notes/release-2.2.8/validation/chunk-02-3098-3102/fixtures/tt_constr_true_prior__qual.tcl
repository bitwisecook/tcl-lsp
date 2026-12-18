package require tcltest
::tcltest::testConstraint yes 1
::tcltest::test t1 {d} -constraints yes -body {set x 1}
::tcltest::test t2 {d} -body {puts $x}

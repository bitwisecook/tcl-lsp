package require tcltest
::tcltest::testConstraint no 0
::tcltest::test t1 {d} -constraints no -body {set x 1}
::tcltest::test t2 {d} -body {puts $x}

package require tcltest
::tcltest::testConstraint no 0
::tcltest::test t1 {d} -constraints no -setup {set x 1} -body {} -cleanup {puts $x}
::tcltest::test t2 {d} -body {puts $x}

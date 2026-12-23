package require tcltest
::tcltest::testConstraint hasx 1
::tcltest::test t1 {d} -constraints hasx -body {puts $x}

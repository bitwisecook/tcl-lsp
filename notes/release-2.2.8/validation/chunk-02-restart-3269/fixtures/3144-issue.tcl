package require tcltest
::tcltest::testConstraint hasx [info exists x]
::tcltest::test t1 {d} -constraints hasx -body {puts $x}

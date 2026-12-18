package require tcltest
::tcltest::testConstraint hasx $nope
::tcltest::test t1 {d} -constraints hasx -body {}

package require tcltest
set c yes
::tcltest::testConstraint yes 1
::tcltest::test t1 {d} -constraints $c -body {}

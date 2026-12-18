package require tcltest
set x 1
::tcltest::test t1 {d} -body {}
::tcltest::test u1 {d} -body "puts $x"

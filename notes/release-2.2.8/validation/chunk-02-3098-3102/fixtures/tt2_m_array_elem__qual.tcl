package require tcltest
set a(1) 1
::tcltest::test t1 {d} -body {}
::tcltest::test u$a(1) {d} -body {}

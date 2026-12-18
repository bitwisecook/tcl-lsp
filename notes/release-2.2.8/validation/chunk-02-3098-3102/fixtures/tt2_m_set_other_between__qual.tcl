package require tcltest
set n 1
::tcltest::test t1 {d} -body {}
set m 2
::tcltest::test u$n {d} -body {}

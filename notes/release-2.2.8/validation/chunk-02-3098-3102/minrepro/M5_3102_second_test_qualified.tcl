package require tcltest
set i 1
::tcltest::test t1 {d} -body {}
::tcltest::test u$i {d} -body {}

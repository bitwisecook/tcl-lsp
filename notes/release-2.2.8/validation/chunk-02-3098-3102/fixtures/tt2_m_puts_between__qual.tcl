package require tcltest
set n 1
::tcltest::test t1 {d} -body {}
puts hi
::tcltest::test u$n {d} -body {}

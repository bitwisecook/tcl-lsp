package require tcltest
::tcltest::test t1 {d} -body {set n 1}
::tcltest::test u$n {d} -body {}

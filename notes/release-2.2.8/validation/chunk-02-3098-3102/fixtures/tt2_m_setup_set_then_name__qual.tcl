package require tcltest
::tcltest::test t1 {d} -setup {set n 1} -body {}
::tcltest::test u$n {d} -body {}

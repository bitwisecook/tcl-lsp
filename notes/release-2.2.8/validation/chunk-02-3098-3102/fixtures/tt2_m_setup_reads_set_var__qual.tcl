package require tcltest
set n 1
::tcltest::test t1 {d} -body {}
::tcltest::test u1 {d} -setup {puts $n} -body {}

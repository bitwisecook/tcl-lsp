package require tcltest
::tcltest::test t1 {d} -setup {puts $x} -body {}
set x 1

package require tcltest
::tcltest::test t1 {d} -body "puts $x"
set x 1

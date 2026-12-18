package require tcltest
set x 1
::tcltest::test t1 {d} -body [list puts $x]

package require tcltest
::tcltest::test t1 {d} -body {} -cleanup {puts $x}
set x 1

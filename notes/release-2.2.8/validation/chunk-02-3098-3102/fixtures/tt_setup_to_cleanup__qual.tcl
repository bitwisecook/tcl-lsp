package require tcltest
::tcltest::test t1 {d} -setup {set x 1} -body {} -cleanup {puts $x}

package require tcltest
set x 1
set b {puts $x}
::tcltest::test t1 {d} -body $b

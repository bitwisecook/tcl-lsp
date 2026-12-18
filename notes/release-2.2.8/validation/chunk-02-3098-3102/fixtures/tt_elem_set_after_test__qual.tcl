package require tcltest
::tcltest::test t1 {d} -body {puts $a(1)}
set a(1) 1

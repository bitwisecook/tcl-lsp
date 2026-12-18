package require tcltest
::tcltest::test t1 {d} -body {regexp {a|(z)} a m s; puts $s}

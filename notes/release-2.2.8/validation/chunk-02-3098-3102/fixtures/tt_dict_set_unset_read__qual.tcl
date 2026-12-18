package require tcltest
::tcltest::test t2 {d} -body {puts [dict get $d a]}

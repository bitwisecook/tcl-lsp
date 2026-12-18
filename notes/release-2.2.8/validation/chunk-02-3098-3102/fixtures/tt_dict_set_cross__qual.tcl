package require tcltest
::tcltest::test t1 {d} -body {dict set d a 1}
::tcltest::test t2 {d} -body {puts [dict get $d a]}

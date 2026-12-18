package require tcltest
::tcltest::test t1 {d} -body {set a(1) 1}
::tcltest::test t2 {d} -body {set k 1; puts $a($k)}

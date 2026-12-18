package require tcltest
::tcltest::test t1 {d} -body {regexp -indices {a} a m; puts $m}

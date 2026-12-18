package require tcltest
::tcltest::test t1 {d} -body {scan x %d n; puts $n}

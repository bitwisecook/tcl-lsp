package require tcltest
::tcltest::test t1 {d} -body {regexp -inline {a} a m; puts $m}

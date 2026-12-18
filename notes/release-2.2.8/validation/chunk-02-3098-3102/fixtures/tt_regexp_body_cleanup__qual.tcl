package require tcltest
::tcltest::test t1 {d} -body {regexp {a} a m} -cleanup {puts $m}

package require tcltest
::tcltest::test t1 {d} -body {regexp {z} a m; puts $m}

package require tcltest
::tcltest::test t1 {d} -body {puts $m}
regexp {a} a m

package require tcltest
::tcltest::test t1 {d} -body {scan {1 x} {%d %d} a b; puts $b}

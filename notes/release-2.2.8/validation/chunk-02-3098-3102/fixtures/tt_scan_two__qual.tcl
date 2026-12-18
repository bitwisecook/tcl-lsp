package require tcltest
::tcltest::test t1 {d} -body {scan {1 2} {%d %d} a b; puts $b}

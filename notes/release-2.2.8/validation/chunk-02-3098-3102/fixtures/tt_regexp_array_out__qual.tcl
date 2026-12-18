package require tcltest
::tcltest::test t1 {d} -body {regexp {a} a m(1); puts $m(1)}

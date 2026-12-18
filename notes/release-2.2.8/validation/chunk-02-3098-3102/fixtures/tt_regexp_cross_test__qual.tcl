package require tcltest
::tcltest::test t1 {d} -body {regexp {a} a m}
::tcltest::test t2 {d} -body {puts $m}

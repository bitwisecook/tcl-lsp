package require tcltest
::tcltest::test t1 {d} -body {scan 12 %d n}
::tcltest::test t2 {d} -body {puts $n}

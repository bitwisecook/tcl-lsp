package require tcltest
::tcltest::test t1 {d} -body {set n 0; incr n}
::tcltest::test t2 {d} -body {puts $n}

package require tcltest
::tcltest::test t1 {d} -body {binary scan \x01 c n}
::tcltest::test t2 {d} -body {puts $n}

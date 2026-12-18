package require tcltest
::tcltest::test t1 {d} -body {set x 1}
::tcltest::test t2 {d} -body {} -cleanup {unset x}
::tcltest::test t3 {d} -body {puts $x}

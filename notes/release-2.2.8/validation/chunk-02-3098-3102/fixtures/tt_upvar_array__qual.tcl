package require tcltest
::tcltest::test t1 {d} -body {upvar 0 arr a; set a(1) 1}
::tcltest::test t2 {d} -body {puts $arr(1)}

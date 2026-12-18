package require tcltest
::tcltest::test t1 {d} -body {set a(1) 1; set a(2) 2}
::tcltest::test t2 {d} -body {unset a(2)}
::tcltest::test t3 {d} -body {puts $a(1)}

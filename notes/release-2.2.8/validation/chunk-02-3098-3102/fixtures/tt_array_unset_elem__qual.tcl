package require tcltest
::tcltest::test t1 {d} -body {set a(1) 1}
::tcltest::test t2 {d} -body {unset a(1)}
::tcltest::test t3 {d} -body {puts $a(1)}

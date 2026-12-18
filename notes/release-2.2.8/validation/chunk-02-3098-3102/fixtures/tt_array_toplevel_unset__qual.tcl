package require tcltest
::tcltest::test t1 {d} -body {set a(1) 1}
unset a
::tcltest::test t2 {d} -body {puts $a(1)}

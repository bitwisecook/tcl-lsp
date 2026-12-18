package require tcltest
::tcltest::test t1 {d} -body {set x 1}
::tcltest::test t1 {d} -body {puts $x}

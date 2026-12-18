package require tcltest
::tcltest::test t1 {d} -body {set x 1}
unset x
::tcltest::test t2 {d} -body {puts $x}

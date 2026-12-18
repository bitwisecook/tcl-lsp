package require tcltest
::tcltest::test t1 {d} -body {set x 1}
set y 2
::tcltest::test t2 {d} -body {puts $x}

package require tcltest
::tcltest::test t1 {d} -body {set y 1}
::tcltest::test t2 {d} -body {puts $x}

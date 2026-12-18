package require tcltest
::tcltest::test t1 {d} -constraints nope -body {set x 1}
::tcltest::test t2 {d} -body {puts $x}

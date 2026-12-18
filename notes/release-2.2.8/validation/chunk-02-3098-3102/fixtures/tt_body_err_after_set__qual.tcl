package require tcltest
::tcltest::test t1 {d} -body {set x 1; error boom} -returnCodes error -result boom
::tcltest::test t2 {d} -body {puts $x}

package require tcltest
::tcltest::test t1 {d} -body {error boom; set x 1} -returnCodes error -result boom
::tcltest::test t2 {d} -body {puts $x}

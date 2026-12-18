package require tcltest
::tcltest::test t1 {d} -body {set x abc} -match regexp -result {^a}
::tcltest::test t2 {d} -body {puts $x}

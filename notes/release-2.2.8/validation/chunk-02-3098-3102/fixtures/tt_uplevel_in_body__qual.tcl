package require tcltest
::tcltest::test t1 {d} -body {uplevel 1 {set x 1}}
::tcltest::test t2 {d} -body {puts $x}

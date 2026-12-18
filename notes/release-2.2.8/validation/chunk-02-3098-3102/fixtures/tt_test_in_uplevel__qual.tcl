package require tcltest
proc rt {} {uplevel 1 {::tcltest::test t1 {d} -body {set x 1}}}
rt
::tcltest::test t2 {d} -body {puts $x}

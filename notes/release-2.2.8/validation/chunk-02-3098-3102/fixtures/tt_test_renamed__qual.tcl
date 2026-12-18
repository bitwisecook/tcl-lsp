package require tcltest
rename ::tcltest::test T0
T0 t1 {d} -body {set x 1}
T0 t2 {d} -body {puts $x}

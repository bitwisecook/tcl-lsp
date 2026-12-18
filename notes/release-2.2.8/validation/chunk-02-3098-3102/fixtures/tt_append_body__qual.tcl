package require tcltest
::tcltest::test t1 {d} -body {append s a}
::tcltest::test t2 {d} -body {puts $s}

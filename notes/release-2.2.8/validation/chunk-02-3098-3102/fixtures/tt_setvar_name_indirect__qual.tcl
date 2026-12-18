package require tcltest
::tcltest::test t1 {d} -body {set n x; set $n 1}
::tcltest::test t2 {d} -body {puts $x}

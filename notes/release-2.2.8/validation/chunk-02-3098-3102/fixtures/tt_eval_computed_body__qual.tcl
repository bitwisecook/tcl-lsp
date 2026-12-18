package require tcltest
::tcltest::test t1 {d} -body {set c set; $c x 1}
::tcltest::test t2 {d} -body {puts $x}

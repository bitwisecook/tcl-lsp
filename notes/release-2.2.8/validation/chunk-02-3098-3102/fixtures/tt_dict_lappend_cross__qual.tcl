package require tcltest
::tcltest::test t1 {d} -body {dict lappend d a 1}
::tcltest::test t2 {d} -body {puts $d}

package require tcltest
::tcltest::test t1 {d} -body {lappend l a}
::tcltest::test t2 {d} -body {puts $l}

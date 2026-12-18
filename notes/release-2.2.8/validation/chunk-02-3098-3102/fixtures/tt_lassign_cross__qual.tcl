package require tcltest
::tcltest::test t1 {d} -body {lassign {1 2} p q}
::tcltest::test t2 {d} -body {puts $q}

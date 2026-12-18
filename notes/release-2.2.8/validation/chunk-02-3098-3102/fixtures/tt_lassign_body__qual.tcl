package require tcltest
::tcltest::test t1 {d} -body {lassign {1 2} p q; puts $q}

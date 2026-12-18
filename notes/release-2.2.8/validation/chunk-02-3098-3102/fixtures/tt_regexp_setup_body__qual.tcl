package require tcltest
::tcltest::test t1 {d} -setup {regexp {a} a m} -body {puts $m}

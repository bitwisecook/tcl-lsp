package require tcltest
::tcltest::test t1 {d} -body {binary scan \x01 c n; puts $n}

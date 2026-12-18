package require tcltest
::tcltest::test t1 {d} -body {dict for {k v} {} {}; puts $k}

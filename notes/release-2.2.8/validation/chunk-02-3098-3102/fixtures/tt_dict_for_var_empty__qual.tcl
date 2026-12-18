package require tcltest
set d {}
::tcltest::test t1 {d} -body {dict for {k v} $d {}; puts $k}

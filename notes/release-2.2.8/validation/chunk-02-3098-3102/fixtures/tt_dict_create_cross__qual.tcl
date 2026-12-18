package require tcltest
::tcltest::test t1 {d} -body {set d [dict create a 1]}
::tcltest::test t2 {d} -body {dict for {k v} $d {puts $k}}

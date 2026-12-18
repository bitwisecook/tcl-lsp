package require tcltest
::tcltest::test t1 {d} -body {global gg; set gg 1}
::tcltest::test t2 {d} -body {puts $gg}

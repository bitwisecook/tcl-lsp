package require tcltest
::tcltest::test t1 {d} -body {regexp -all {a} aaa cnt; puts $cnt}

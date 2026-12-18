package require tcltest
::tcltest::test t1 {d} -setup {set data {}} -body {} -cleanup {unset data}
::tcltest::test t2 {d} -setup {lappend data 1} -body {puts $data}

package require tcltest
::tcltest::test t1 {d} -setup {set data {}} -body {lappend data 1} -cleanup {unset data}
::tcltest::test t2 {d} -body {puts $data}

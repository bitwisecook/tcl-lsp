package require tcltest
::tcltest::test t1 {d} -setup {dict for {k v} {a 1} {}} -body {puts $v}

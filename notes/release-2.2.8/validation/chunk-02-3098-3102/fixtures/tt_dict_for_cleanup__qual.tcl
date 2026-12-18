package require tcltest
::tcltest::test t1 {d} -body {dict for {k v} {a 1} {}} -cleanup {puts $v}

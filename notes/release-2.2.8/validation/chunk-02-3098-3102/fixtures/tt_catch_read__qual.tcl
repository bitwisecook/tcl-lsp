package require tcltest
::tcltest::test t1 {d} -body {catch {puts $x}}

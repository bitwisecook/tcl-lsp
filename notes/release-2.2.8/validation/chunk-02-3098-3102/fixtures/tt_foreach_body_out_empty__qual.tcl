package require tcltest
::tcltest::test t1 {d} -body {foreach e {} {}; puts $e}

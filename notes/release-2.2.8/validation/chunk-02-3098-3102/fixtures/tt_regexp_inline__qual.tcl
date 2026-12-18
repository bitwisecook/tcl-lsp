package require tcltest
::tcltest::test t1 {d} -body {set l [regexp -inline {a} a]; puts $l}

package require tcltest
::tcltest::test t1 {d} -body {if {[info exists x]} {puts $x}}

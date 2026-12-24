set argc 1; package require tcltest
::tcltest::test t d -body {set a(k) 1; if {[info exists a(j)]} {puts hi}; puts $z}

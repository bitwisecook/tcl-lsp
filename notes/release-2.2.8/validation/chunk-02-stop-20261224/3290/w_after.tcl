set argc 1; package require tcltest
::tcltest::test t d -body {set a(k) 1; unset a(k); if {[info exists a(k)]} {puts hi}; puts $a(k)}

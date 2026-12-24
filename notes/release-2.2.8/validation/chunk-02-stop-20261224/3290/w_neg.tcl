set argc 1; package require tcltest
::tcltest::test t d -body {array set a {k 1}; unset a; if {![info exists a(k)]} {puts $a(k)}}

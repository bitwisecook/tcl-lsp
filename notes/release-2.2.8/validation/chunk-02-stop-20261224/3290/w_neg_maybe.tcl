set argc 1; package require tcltest
::tcltest::test t d -body {if {$argc-1} {set a(k) 1}; if {![info exists a(k)]} {puts $a(k)}}

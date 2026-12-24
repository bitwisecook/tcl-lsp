set argc 1; package require tcltest
::tcltest::test t d -body {if {$argc} {set a(k) 1}; set i k; if {[info exists a($i)]} {puts $a($i)}}

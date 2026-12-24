set argc 1; package require tcltest
::tcltest::test t d -body {if {$argc} {set a(k) 1}; while {[info exists a(k)]} {puts $a(k); unset a(k)}}

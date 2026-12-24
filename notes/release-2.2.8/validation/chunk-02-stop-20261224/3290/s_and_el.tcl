set argc 1; package require tcltest
::tcltest::test t d -body {if {$argc} {set a(k) 1; set a(j) 1}; if {[info exists a(k)] && [info exists a(j)]} {puts $a(k)$a(j)}}

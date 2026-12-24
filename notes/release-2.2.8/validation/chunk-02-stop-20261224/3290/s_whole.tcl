set argc 1; package require tcltest
::tcltest::test t d -body {if {$argc} {set a(k) 1}; if {[array exists a]} {puts $a(k)}}

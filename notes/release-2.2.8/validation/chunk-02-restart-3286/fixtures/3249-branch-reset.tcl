package require tcltest
::tcltest::test t d -body {set ::x 1; if {$argc} {unset ::x; set ::x 2}; puts $::x}

package require tcltest
::tcltest::test t d -body {set ::x 1; if {$argc >= 0} {unset ::x}; puts $::x}

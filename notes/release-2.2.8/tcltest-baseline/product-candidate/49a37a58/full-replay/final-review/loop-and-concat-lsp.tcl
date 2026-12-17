package require tcltest
::tcltest::test loop {} -body {while {1} {set found 1; break}; list $found}
::tcltest::test concat {} -body {eval {set applied} 1; list $applied}

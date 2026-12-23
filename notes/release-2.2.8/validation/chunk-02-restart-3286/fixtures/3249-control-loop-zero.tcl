package require tcltest
::tcltest::test t d -body {set ::go 0; while {$::go} {set z 1}; puts $z}

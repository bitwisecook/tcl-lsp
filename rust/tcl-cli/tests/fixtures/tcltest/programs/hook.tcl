package require tcltest
proc ::tcltest::cleanupTestsHook {} {puts x}
::tcltest::cleanupTests

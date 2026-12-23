package require tcltest
namespace eval q {}
set ::q::x 1
::tcltest::test t d -body {puts $x}

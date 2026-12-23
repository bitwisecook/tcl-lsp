package require tcltest
namespace import ::tcltest::*
test s d {set ::x 1} 1
::tcltest::test t d -body {puts $x}

package require tcltest
namespace import ::tcltest::*
test a b -match regexp -body {set x 1} -result {(}

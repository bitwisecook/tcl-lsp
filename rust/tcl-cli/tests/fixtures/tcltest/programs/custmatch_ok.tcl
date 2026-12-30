package require tcltest
namespace import ::tcltest::*
customMatch globb {string match}
test a b -match globb -body {set x 1} -result 1

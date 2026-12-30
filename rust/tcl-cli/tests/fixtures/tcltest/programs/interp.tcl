package require tcltest
namespace import ::tcltest::*
testConstraint exec 1
test a b -constraints exec -body {exec [interpreter] << {puts hi}} -result hi

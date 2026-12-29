package require tcltest
namespace eval ::t { namespace import ::tcltest::*
variable v 1
test a b -body {set v} -result 1
cleanupTests }
namespace delete ::t

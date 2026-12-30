package require tcltest
namespace import ::tcltest::*
test a b -body {string length} -returnCodes 1 -match glob -result *

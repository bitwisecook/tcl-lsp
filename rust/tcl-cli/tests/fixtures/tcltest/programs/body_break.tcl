package require tcltest
namespace import ::tcltest::*
test a b -returnCodes break -body {break} -result {}

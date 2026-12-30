package require tcltest
namespace import ::tcltest::*
test a b -returnCodes 2 -body {return -code return 7} -result 7

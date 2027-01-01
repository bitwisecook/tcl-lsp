package require tcltest
namespace import ::tcltest::*
test a b -body {return 5} -result 5
set x 1

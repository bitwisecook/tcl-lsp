package require tcltest
namespace import ::tcltest::*
test a b -setup {return 1} -body {set x 1} -result 1

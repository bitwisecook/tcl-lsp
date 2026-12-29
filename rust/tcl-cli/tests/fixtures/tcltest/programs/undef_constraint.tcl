package require tcltest
namespace import ::tcltest::*
test a b -constraints unixx -body {set x 1} -result 1

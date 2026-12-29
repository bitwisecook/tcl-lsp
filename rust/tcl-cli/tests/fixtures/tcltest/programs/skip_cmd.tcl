package require tcltest
namespace import ::tcltest::*
test a b -body {::tcltest::Skip because} -result 1

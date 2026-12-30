package require tcltest
namespace import ::tcltest::*
test a b -returnCodes {normal Error} -body {error x} -result x

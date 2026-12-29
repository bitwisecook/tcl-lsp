package require tcltest
namespace import ::tcltest::*
test a b -returnCodes eror -body {error x} -result x

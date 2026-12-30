package require tcltest
namespace import ::tcltest::*
test a b -body {puts hi} -output "hi\n"

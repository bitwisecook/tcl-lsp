package require tcltest
namespace import ::tcltest::*
set o {-body {set x 1} -result 1}
test a b {*}$o

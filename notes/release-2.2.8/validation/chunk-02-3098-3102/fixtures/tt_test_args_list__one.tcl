package require tcltest
namespace import ::tcltest::test
set opts {-body {puts $x}}
test t1 {d} {*}$opts

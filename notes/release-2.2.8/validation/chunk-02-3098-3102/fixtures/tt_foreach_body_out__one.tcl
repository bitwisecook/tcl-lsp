package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {foreach e {a b} {}; puts $e}

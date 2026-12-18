package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {foreach e {} {}; puts $e}

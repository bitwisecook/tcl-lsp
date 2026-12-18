package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {catch {puts $x}}

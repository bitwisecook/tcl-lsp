package require tcltest
namespace import ::tcltest::test
test a {d} -body {set n 1}
test b {d} -body {puts $n}
test c {d} -body {puts $n}

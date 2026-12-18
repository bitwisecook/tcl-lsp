package require tcltest
namespace import ::tcltest::test
set n 1
catch {test t$n {d} -body {}}

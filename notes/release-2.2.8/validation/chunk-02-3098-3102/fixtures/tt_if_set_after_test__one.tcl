package require tcltest
namespace import ::tcltest::test
if {1} {
    test t1 {d} -body {puts $x}
}
set x 1

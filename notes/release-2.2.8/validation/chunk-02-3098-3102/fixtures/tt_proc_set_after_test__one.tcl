package require tcltest
namespace import ::tcltest::test
proc run {} {
    test t1 {d} -body {puts $x}
    set x 1
}
run

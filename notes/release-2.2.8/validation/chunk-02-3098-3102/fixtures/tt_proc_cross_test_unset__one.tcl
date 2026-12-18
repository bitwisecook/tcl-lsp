package require tcltest
namespace import ::tcltest::test
proc run {} {
    test t2 {d} -body {puts $x}
}
run

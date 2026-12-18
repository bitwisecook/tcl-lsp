package require tcltest
namespace import ::tcltest::test
proc run {} {
    test t1 {d} -body {regexp {a} a m; puts $m}
}
run

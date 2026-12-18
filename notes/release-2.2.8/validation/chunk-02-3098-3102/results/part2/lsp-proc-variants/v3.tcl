package require tcltest
namespace import ::tcltest::*
proc run {} {
    test t1 {d} -body {regexp {a} a m}
    test t2 {d} -body {puts $m}
}
run

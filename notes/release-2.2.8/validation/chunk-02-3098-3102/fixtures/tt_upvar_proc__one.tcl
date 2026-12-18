package require tcltest
namespace import ::tcltest::test
proc run {} {
    test t1 {d} -body {upvar 1 loc y; set y 1}
    test t2 {d} -body {puts $loc}
}
run

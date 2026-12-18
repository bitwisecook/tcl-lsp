package require tcltest
namespace import ::tcltest::test
namespace eval ns {
    test t1 {d} -body {variable v; set v 1}
    test t2 {d} -body {variable v; puts $v}
}

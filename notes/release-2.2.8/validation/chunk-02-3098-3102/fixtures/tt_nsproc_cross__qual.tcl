package require tcltest
namespace eval ns {
    ::tcltest::test t1 {d} -body {variable v; set v 1}
    ::tcltest::test t2 {d} -body {variable v; puts $v}
}

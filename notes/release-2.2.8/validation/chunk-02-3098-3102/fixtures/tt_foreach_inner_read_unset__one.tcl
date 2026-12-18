package require tcltest
namespace import ::tcltest::test
foreach i {1 2} {
    test t$i {d} -body {puts $nope}
}

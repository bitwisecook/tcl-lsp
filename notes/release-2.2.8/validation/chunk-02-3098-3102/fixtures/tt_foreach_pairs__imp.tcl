package require tcltest
namespace import ::tcltest::*
foreach {a b} {1 2 3 4} {
    test t$a {d} -body {} -result $b
}

package require tcltest
namespace import ::tcltest::*
foreach i {1 2} {
    test t$i {d} -constraints $i -body {}
}

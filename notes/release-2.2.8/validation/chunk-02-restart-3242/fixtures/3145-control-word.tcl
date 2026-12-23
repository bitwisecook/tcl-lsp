package require tcltest
namespace import ::tcltest::*
foreach i {1 2} {
    test a-$i {d} -body {}
    test b-$nope {d} -body {}
}
